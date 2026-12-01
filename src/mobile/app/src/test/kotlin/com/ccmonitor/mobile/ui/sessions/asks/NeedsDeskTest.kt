package com.ccmonitor.mobile.ui.sessions.asks

import com.ccmonitor.mobile.core.claude.link.EMPTY_BOOK
import com.ccmonitor.mobile.core.claude.link.RawJson
import com.ccmonitor.mobile.core.claude.link.Reply
import com.ccmonitor.mobile.core.copy.DurationFormat
import com.ccmonitor.mobile.core.copy.copyText
import com.ccmonitor.mobile.core.wire.Wire
import com.ccmonitor.mobile.core.wire.gen.AskEnd
import com.ccmonitor.mobile.core.wire.gen.Changed
import com.ccmonitor.mobile.core.wire.gen.FactsClock
import com.ccmonitor.mobile.core.wire.gen.Failed
import com.ccmonitor.mobile.core.wire.gen.Needs
import com.ccmonitor.mobile.core.wire.gen.NeedsAsk
import com.ccmonitor.mobile.core.wire.gen.NeedsChoiceRow
import com.ccmonitor.mobile.core.wire.gen.SessionBook
import com.ccmonitor.mobile.ui.Faces
import com.ccmonitor.mobile.ui.sessions.record.FakeCoreLink
import com.ccmonitor.mobile.ui.sessions.record.liveSeat
import com.squareup.moshi.Moshi
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/** 脸上会走的那一截的起点（那台的钟，毫秒）。 */
private const val CLOCK_FROM = 1_000_000L

/** 本机此刻（墙钟，毫秒）：与 [CLOCK_FROM] 故意错开，「已等」只照板上那一项的起点（不照脸上那一截）。 */
private const val NOW = 100_000L

/** 板上那一项的起点：核心收下那一刻已换成本机的（`cmd_wire::frame::received_needs`），此刻已等 12 s。 */
private const val SINCE = NOW - 12_000L

/**
 * 一条会话的需手动：读需手动板上那台那一份里这一条（这里不另问）、答走 `needs-answer`（同桌面那一条命令），答完叫板重问。
 * 字 · 选项 · 次序 · 附话要求全照那台那一份（跨语言金样 `needs-ask.golden.json`），手机只排版。
 */
@OptIn(ExperimentalCoroutinesApi::class)
class NeedsDeskTest {
    @Suppress("UNCHECKED_CAST")
    private val golden: Map<String, Any?> =
        Moshi
            .Builder()
            .build()
            .adapter(Any::class.java)
            .fromJson(File(repoRoot(), "tests/__fixtures__/needs-ask.golden.json").readText()) as Map<String, Any?>

    private fun repoRoot(): File =
        generateSequence(File("").absoluteFile) { it.parentFile }.first { File(it, "tests/__fixtures__").isDirectory && File(it, "src/backend/lib.rs").isFile }

    private fun needs(
        ask: String?,
        manual: String? = null,
        call: String? = null,
    ): Map<String, Any?> =
        mapOf(
            "kind" to if (ask == null) "unknown" else "approve",
            "call" to call,
            "text" to "等批准",
            "head" to "等批准 · Bash",
            "headCode" to "touch a.txt",
            "tone" to "need",
            "rank" to 0.0,
            "sinceMs" to SINCE.toDouble(),
            "ask" to ask?.let { golden[it] },
            "manualText" to manual,
        )

    /**
     * 那台此刻的 `sessions-needs`：这一条会话挂着 [mine]（`null` ＝ 没有），另一条会话挂着一条批准。
     * [mine] 一换，这条会话的脸跟着换（那台两处同一份：脸带在等的那一份 · 板上列它）；只换一边的判据直接摆 [onMine] 那一侧。
     */
    private class Board {
        var onMine: (Map<String, Any?>?) -> Unit = {}
        var mine: Map<String, Any?>? = null
            set(v) {
                field = v
                onMine(v)
            }

        /**
         * 这一条会话上一条请求怎么收的场：那台那一句（`null` ＝ 没收过场）· 留不留着 · 收的是哪一条（缺省是金样里批准那一条的 id）。
         * 那台把它跟在等的那一份写在同一张脸上（`face.askEnd`）：一改，脸跟着换。
         */
        var answered: String? = null
            set(v) {
                field = v
                onMine(mine)
            }
        var stays: Boolean = true
            set(v) {
                field = v
                onMine(mine)
            }
        var endId: String = "ask-1"
            set(v) {
                field = v
                onMine(mine)
            }

        fun end(): AskEnd? = answered?.let { AskEnd(endId, it, stays) }

        /** 核心把这一条分进哪一列（`"asks"` · `"manual"`）；`null` ⇒ 照核心那一判（交了 ask ⇒ 待答请求）。 */
        var column: String? = null

        /** 这一条那一项上那台写好的会走的那一句（`{dur}` 空位）。 */
        val clock: Map<String, Any?> = mapOf("text" to "核心·t {dur}", "head" to "核心·h {dur}")

        fun reply(): Reply =
            Reply.Ok(
                mapOf(
                    "ended" to
                        listOfNotNull(
                            answered?.let { mapOf("sid" to "s1", "end" to mapOf("id" to endId, "said" to it, "stays" to stays)) },
                            mapOf("sid" to "other", "end" to mapOf("id" to "ask-other", "said" to "别的会话那一句", "stays" to true)),
                        ),
                    "items" to
                        sessionItems(
                            listOfNotNull(
                                mine?.let { mapOf("sid" to "s1", "label" to "标题 s1", "face" to Faces.raw["live-needs-you-tmux"], "needs" to it) },
                                mapOf("sid" to "other", "label" to "标题 other", "face" to Faces.raw["live-needs-you-tmux"], "needs" to mapOf("kind" to "answer", "text" to "等回答", "head" to "等回答", "tone" to "need", "rank" to 1.0)),
                            ),
                        ).map { if ((it["session"] as Map<*, *>)["sid"] == "s1") it + ("clock" to clock) else it },
                ),
            )
    }

    /**
     * 核心问一圈那一口的替身（只这一台 `box`）：照那台那条流问 `sessions-needs`（判据照它数问了几次），整份照合好的那一形交回
     * （每项 · 每条收场的带上是 `box`）。合法本身另有 Rust 判据管。
     */
    @Suppress("UNCHECKED_CAST")
    private fun coreOf(
        link: FakeCoreLink,
        board: Board,
    ): suspend (String) -> String =
        {
            val data = (link.call("sessions-needs", null) as Reply.Ok).data as Map<String, Any?>
            val items = data.getValue("items") as List<Any?>
            // 分两列照核心那一判（会话且交了 ask ⇒ 待答请求；判据可点名本条进哪一列），合法本身另有 Rust 判据管。
            val (asks, manual) =
                items.partition {
                    val x = it as Map<String, Any?>
                    val session = x["session"] as Map<String, Any?>?
                    val named = board.column?.takeIf { session?.get("sid") == "s1" }
                    named?.let { c -> c == "asks" } ?: (x["kind"] == "session" && (session?.get("needs") as Map<String, Any?>?)?.get("ask") != null)
                }
            val column = { xs: List<Any?>, head: String ->
                mapOf("items" to xs.map { mapOf("origin" to "box", "item" to it) }, "total" to xs.size, "head" to head, "sure" to true)
            }
            RawJson.write(
                mapOf(
                    "asks" to column(asks, "核心·待答请求"),
                    "manual" to column(manual, "核心·头"),
                    "unreadable" to emptyList<Any>(),
                    "down" to emptyList<Any>(),
                    "ended" to (data.getValue("ended") as List<Map<String, Any?>>).map { it + ("origin" to "box") },
                    "windowTitle" to "核心·标题",
                ),
            )
        }

    /** 簿里这一条（s1）的脸：在等 ⇒ 带那一份 ＋ 会走的那一截（从 [CLOCK_FROM] 起）；不在等 ⇒ 在跑那一张；都带上收场那一格 [end]。 */
    private fun bookWith(
        needs: Map<String, Any?>?,
        end: AskEnd? = null,
    ): SessionBook {
        val face =
            needs?.let { Faces.of("live-needs-you-tmux").copy(needs = Wire.bind<Needs>(it) ?: error("装不进 Needs"), clock = FactsClock("核心·h {dur}", CLOCK_FROM)) }
                ?: Faces.of("live-working-plain")
        return EMPTY_BOOK.copy(live = mapOf("s1" to liveSeat("s1", face.copy(askEnd = end))))
    }

    private class Rig(
        val link: FakeCoreLink,
        val board: Board,
        val pushes: MutableSharedFlow<Changed>,
        val desk: NeedsDesk,
    )

    private fun TestScope.rig(
        mine: Map<String, Any?>?,
        column: String? = null,
        answer: (Map<String, Any?>?) -> Reply = { Reply.Ok(mapOf("result" to "answered")) },
    ): Rig {
        val link = FakeCoreLink()
        val board =
            Board().also {
                it.onMine = { n -> link.table.value = bookWith(n, it.end()) }
                it.mine = mine
                it.column = column
            }
        link.answer = { cmd, args ->
            when (cmd) {
                "sessions-needs" -> board.reply()
                "needs-answer" -> answer(args)
                else -> Reply.LinkDown
            }
        }
        val pushes = MutableSharedFlow<Changed>(extraBufferCapacity = 16)
        val needs = NeedsBoard(MutableStateFlow(mapOf("box" to NeedsSource(link, pushes) { 1L })), backgroundScope, coreOf(link, board))
        val desk = NeedsDesk(link, needs.state, "box", needs::reask, MutableStateFlow("s1"), "box", backgroundScope)
        runCurrent()
        advanceTimeBy(NeedsBoard.DEBOUNCE_MS + 1)
        runCurrent()
        return Rig(link, board, pushes, desk)
    }

    private fun TestScope.settle() {
        advanceTimeBy(NeedsBoard.DEBOUNCE_MS + 1)
        runCurrent()
    }

    @Test
    fun `钉条：这一条会话的那一份，字照那台；别的会话的不上`() =
        runTest {
            val r = rig(needs("approve"))
            val bar = r.desk.state.value.bar!!
            assertEquals("等批准 · Bash", bar.head)
            assertEquals("touch a.txt", bar.line2)
            assertTrue("挂着请求 ⇒ 有［答］", bar.canAnswer)
            assertEquals("界面答得了的 ⇒ 抬头是待答请求", copyText("needs.asks.title"), bar.title)
            // 第一行是脸上会走的那一句（`face.clock` 的字）；已等 ＝ 板上那一项那台给的 12 s ＋ 本机从收到起走过的（跟脸上的 `from` 无关）。
            assertEquals(DurationFormat.clock("核心·h {dur}", 0L, null, 15_000L), bar.firstLine(NOW + 3_000L))
            assertEquals(DurationFormat.clock("核心·h {dur}", 0L, null, 72_000L), bar.firstLine(NOW + 60_000L))
        }

    @Test
    fun `已等只算此刻 − 起点：抽屉与钉条同一个数（起点核心收下那一刻已换成本机的）；板上对不上 ⇒ 第一行是 head、抽屉不出已等`() =
        runTest {
            val r = rig(needs("approve"))
            r.desk.open()
            assertEquals(
                DurationFormat.clock("{dur}", 0L, null, 15_000L),
                r.desk.state.value.sheet!!
                    .waited(NOW + 3_000L),
            )
            // 脸换成另一份（另一步），板还没重问到：对不上 ⇒ 说不出已等多久。
            r.link.table.value = bookWith(needs("approve", call = "c2"))
            runCurrent()
            val bar = r.desk.state.value.bar!!
            assertEquals("等批准 · Bash", bar.firstLine(NOW + 3_000L))
            r.desk.dismiss()
            r.desk.open()
            assertNull(
                r.desk.state.value.sheet!!
                    .waited(NOW + 3_000L),
            )
        }

    @Test
    fun `收场那一句照脸上那一格：收的不是抽屉画着的那一条 ⇒ 不定别处先答了；是它才照它；不读板上的 ended`() =
        runTest {
            val r = rig(needs("approve"))
            r.desk.open()
            r.board.stays = false
            r.board.endId = "ask-prev"
            r.board.answered = "上一条"
            // 那一份从脸上没了，脸上那一格收的是更早那一条。
            r.board.mine = null
            runCurrent()
            assertNull(
                "收的不是抽屉画着的那一条 ⇒ 不定 gone",
                r.desk.state.value.sheet!!
                    .gone,
            )
            // 板上说收的就是这一条，脸上没说 ⇒ 也不定（只读脸）。
            r.board.onMine = { n -> r.link.table.value = bookWith(n, null) }
            r.board.endId = "ask-1"
            r.pushes.emit(Changed.Needs("s1"))
            settle()
            assertNull(
                "板上那一句不读",
                r.desk.state.value.sheet!!
                    .gone,
            )
            r.link.table.value = bookWith(null, AskEnd("ask-1", "终端答了", false))
            runCurrent()
            assertEquals(
                "脸上那一格收的正是它 ⇒ 照它",
                "终端答了",
                r.desk.state.value.sheet!!
                    .gone,
            )
        }

    @Test
    fun `在等的那一份只读脸：板上没有、脸带 ⇒ 照脸画；板上有、脸不带 ⇒ 不画`() =
        runTest {
            val r = rig(null)
            r.link.table.value = bookWith(needs("approve"))
            runCurrent()
            assertEquals(
                "板上没有这一条也照脸画",
                "touch a.txt",
                r.desk.state.value.bar
                    ?.line2,
            )
            r.board.onMine = {}
            r.board.mine = needs("approve")
            r.link.table.value = bookWith(null)
            r.pushes.emit(Changed.Needs("s1"))
            settle()
            assertNull("脸不带 ⇒ 板上有也不画", r.desk.state.value.bar)
        }

    @Test
    fun `替人答过的那一句：没在等时照那台那一句画一行、没有钉条；抽屉开着时那一份没了就写这一句；再挂上提问就换回钉条`() =
        runTest {
            val r = rig(needs("approve"))
            r.desk.open()
            assertNull(r.desk.state.value.answered)
            r.board.mine = null
            r.board.answered = "10m 无人答 · 已自动答：继续"
            r.pushes.emit(Changed.Needs("s1"))
            settle()
            val ui = r.desk.state.value
            assertNull(ui.bar)
            assertEquals("10m 无人答 · 已自动答：继续", ui.answered)
            assertEquals("10m 无人答 · 已自动答：继续", ui.sheet?.gone)
            r.desk.dismiss()
            r.board.mine = needs("approve")
            r.board.answered = null
            r.pushes.emit(Changed.Needs("s1"))
            settle()
            assertNull(r.desk.state.value.answered)
            assertNotNull(r.desk.state.value.bar)
        }

    @Test
    fun `流里在等的那一步：那台给了是哪个调用 ⇒ 交出调用 id 与那台写好的字；判不出 ⇒ 不标；不等了 ⇒ 撤掉`() =
        runTest {
            val r = rig(needs("approve", call = "toolu_1"))
            assertEquals(AwaitingStep("toolu_1", "等批准"), r.desk.state.value.awaiting)
            r.board.mine = needs("approve")
            r.pushes.emit(Changed.Needs("s1"))
            settle()
            assertNull("判不出是哪一步 ⇒ 不标", r.desk.state.value.awaiting)
            r.board.mine = null
            r.pushes.emit(Changed.Needs("s1"))
            settle()
            assertNull(r.desk.state.value.awaiting)
        }

    @Test
    fun `答不了的（ask 为空）：第二行写那台那一句，没有［答］，也不给在终端里打开`() =
        runTest {
            val r = rig(needs(null, manual = "只能在终端里答"))
            val bar = r.desk.state.value.bar!!
            assertEquals("只能在终端里答", bar.line2)
            assertFalse(bar.canAnswer)
            assertEquals("答不了的 ⇒ 抬头是需手动", copyText("beSession.needs.unknown"), bar.title)
            r.desk.open()
            assertNull("答不了的不升抽屉", r.desk.state.value.sheet)
        }

    @Test
    fun `挡着终端的那一条在核心的需手动列：抬头需手动、第二行在终端中处理、没有［答］`() =
        runTest {
            val r = rig(needs(null, manual = copyText("beAsk.manual.inTerminal")))
            val bar = r.desk.state.value.bar!!
            assertEquals(copyText("beSession.needs.unknown"), bar.title)
            assertEquals(copyText("beAsk.manual.inTerminal"), bar.line2)
            assertFalse("那台那一句用界面字体", bar.code)
            assertFalse(bar.canAnswer)
        }

    @Test
    fun `抬头 · 第二行 · 有没有［答］只照脸上那一份带不带 ask，不看板上分在哪一列`() =
        runTest {
            val r = rig(needs(null, manual = "核心·答不了那一句"), column = "asks")
            val bar = r.desk.state.value.bar!!
            assertEquals("不带 ask ⇒ 抬头是需手动", copyText("beSession.needs.unknown"), bar.title)
            assertEquals("需手动 ⇒ 第二行是 manualText", "核心·答不了那一句", bar.line2)
            assertFalse(bar.code)
            assertFalse("不带 ask ⇒ 没有［答］", bar.canAnswer)
            r.desk.open()
            assertNull("不带 ask ⇒ 不升抽屉", r.desk.state.value.sheet)
            r.board.column = "manual"
            r.board.mine = needs("approve")
            r.pushes.emit(Changed.Needs("s1"))
            settle()
            val again = r.desk.state.value.bar!!
            assertEquals("带 ask ⇒ 抬头是待答请求（板上分在需手动列也一样）", copyText("needs.asks.title"), again.title)
            assertEquals("待答请求 ⇒ 第二行是 headCode", "touch a.txt", again.line2)
            assertTrue(again.canAnswer)
        }

    @Test
    fun `推 changed needs ⇒ 板重问那一台、这一条跟着换；别的主题不问`() =
        runTest {
            val r = rig(null)
            assertNull(r.desk.state.value.bar)
            val before = r.link.calls("sessions-needs").size
            r.pushes.emit(Changed.Tasks("s1"))
            settle()
            assertEquals(before, r.link.calls("sessions-needs").size)
            r.board.mine = needs("approve")
            r.pushes.emit(Changed.Needs("s1"))
            settle()
            assertEquals(before + 1, r.link.calls("sessions-needs").size)
            assertNotNull(r.desk.state.value.bar)
        }

    @Test
    fun `答批准：入参照那台的 id；答上了 ⇒ 抽屉收起，同一份不再给［答］，重问没了钉条才消失`() =
        runTest {
            val r = rig(needs("approve"))
            r.desk.open()
            assertEquals(
                "ask-1",
                r.desk.state.value.sheet!!
                    .ask.id,
            )
            r.desk.pick("always-0")
            runCurrent()
            assertEquals(listOf(mapOf("sid" to "s1", "ask" to "ask-1", "choice" to "always-0")), r.link.calls("needs-answer"))
            assertNull("答上了 ⇒ 抽屉收起", r.desk.state.value.sheet)
            assertFalse(
                "那一份已答过 ⇒ 不再给［答］",
                r.desk.state.value.bar!!
                    .canAnswer,
            )
            r.board.mine = null
            r.pushes.emit(Changed.Needs("s1"))
            settle()
            assertNull(r.desk.state.value.bar)
        }

    @Test
    fun `送出那一刻：那一颗在转、别的都不能点（再点不再交）`() =
        runTest {
            val gate = kotlinx.coroutines.CompletableDeferred<Reply>()
            val link = FakeCoreLink()
            val board =
                Board().also {
                    it.onMine = { n -> link.table.value = bookWith(n) }
                    it.mine = needs("approve")
                }
            link.answer = { cmd, _ -> if (cmd == "sessions-needs") board.reply() else Reply.LinkDown }
            val needs = NeedsBoard(MutableStateFlow(mapOf("box" to NeedsSource(link, MutableSharedFlow()) { 1L })), backgroundScope, coreOf(link, board))
            val desk = NeedsDesk(link, needs.state, "box", needs::reask, MutableStateFlow("s1"), "box", backgroundScope, answerCall = { _, _ -> gate.await() })
            settle()
            desk.open()
            desk.pick("allow")
            runCurrent()
            assertEquals(
                "allow",
                desk.state.value.sheet!!
                    .sending,
            )
            desk.pick("deny")
            runCurrent()
            assertEquals(
                "allow",
                desk.state.value.sheet!!
                    .sending,
            )
            gate.complete(Reply.Ok(mapOf("result" to "answered")))
            runCurrent()
            assertNull(desk.state.value.sheet)
        }

    @Test
    fun `别处先答了（点了才知道）：按钮全灰 ＋ 那台那一句 ＋ 只留关闭；随后重问`() =
        runTest {
            val r = rig(needs("approve")) { Reply.Ok(mapOf("result" to "gone", "said" to "已在终端答过或已关闭")) }
            r.desk.open()
            val before = r.link.calls("sessions-needs").size
            r.desk.pick("allow")
            runCurrent()
            val sheet = r.desk.state.value.sheet!!
            assertEquals("已在终端答过或已关闭", sheet.gone)
            assertTrue(sheet.locked)
            settle()
            assertTrue("随后重问", r.link.calls("sessions-needs").size > before)
            r.desk.pick("deny")
            runCurrent()
            assertEquals("灰了不再交", 1, r.link.calls("needs-answer").size)
            r.desk.dismiss()
            assertNull(r.desk.state.value.sheet)
        }

    @Test
    fun `别处先答了（没点、重问里那条请求没了）：那台给了 ended ⇒ 同一态、那一句照那台；没给 ⇒ 抽屉照旧开着，不兜底`() =
        runTest {
            val r = rig(needs("approve"))
            r.desk.open()
            r.board.mine = null
            r.pushes.emit(Changed.Needs("s1"))
            settle()
            assertNull(
                "那台没说怎么收的场 ⇒ 不转 gone、不另写一句",
                r.desk.state.value.sheet!!
                    .gone,
            )
            assertNull("钉条随重问消失", r.desk.state.value.bar)
            r.board.answered = "N-别处已答"
            r.board.stays = false
            r.pushes.emit(Changed.Needs("s1"))
            settle()
            assertEquals(
                "N-别处已答",
                r.desk.state.value.sheet!!
                    .gone,
            )
            assertNull("不留着的那一句不另画一行", r.desk.state.value.answered)
        }

    @Test
    fun `没答成（别的原因）：那一句 ＋ 详情，按钮照旧可点`() =
        runTest {
            val r = rig(needs("approve")) { Reply.Failed(Failed("not_found", "未找到该请求", "detail-x")) }
            r.desk.open()
            r.desk.pick("allow")
            runCurrent()
            val sheet = r.desk.state.value.sheet!!
            assertEquals("未找到该请求", sheet.failed?.text)
            assertEquals("detail-x", sheet.failed?.detail)
            assertNull(sheet.sending)
            assertFalse(sheet.locked)
        }

    @Test
    fun `拒绝并说明：先换成输入框；必附的空着不交；写了就带上那一句`() =
        runTest {
            val r = rig(needs("approve"))
            r.desk.open()
            r.desk.pick("deny-note")
            runCurrent()
            assertEquals(
                "deny-note",
                r.desk.state.value.sheet!!
                    .noteFor,
            )
            assertTrue(r.link.calls("needs-answer").isEmpty())
            r.desk.sendNote("  ")
            runCurrent()
            assertTrue("必附的空着不交", r.link.calls("needs-answer").isEmpty())
            r.desk.cancelNote()
            assertNull(
                r.desk.state.value.sheet!!
                    .noteFor,
            )
            r.desk.pick("deny-note")
            r.desk.sendNote("别动 build/")
            runCurrent()
            assertEquals(listOf(mapOf("sid" to "s1", "ask" to "ask-1", "choice" to "deny-note", "note" to "别动 build/")), r.link.calls("needs-answer"))
        }

    @Test
    fun `批计划：继续规划可空着交`() =
        runTest {
            val r = rig(needs("plan"))
            r.desk.open()
            r.desk.pick("plan-keep")
            r.desk.sendNote("")
            runCurrent()
            assertEquals(listOf(mapOf("sid" to "s1", "ask" to "ask-3", "choice" to "plan-keep")), r.link.calls("needs-answer"))
        }

    @Test
    fun `答提问：一屏一题，这一题答了才能下一题，末题交每题的答`() =
        runTest {
            val r = rig(needs("question"))
            r.desk.open()
            val s0 = r.desk.state.value.sheet!!
            assertEquals(0, s0.page)
            assertFalse("没选不能下一题", s0.canNext)
            r.desk.toggle("q0o1")
            r.desk.toggle("q0o0") // 单选：换成这一项
            assertEquals(
                setOf("q0o0"),
                r.desk.state.value.sheet!!
                    .picks["q0"]
                    ?.options,
            )
            assertTrue(
                r.desk.state.value.sheet!!
                    .canNext,
            )
            r.desk.next()
            assertEquals(
                1,
                r.desk.state.value.sheet!!
                    .page,
            )
            assertTrue(
                r.desk.state.value.sheet!!
                    .last,
            )
            r.desk.toggle("q1o0")
            r.desk.toggle("q1o1") // 多选：两项都在
            r.desk.toggle("q1o0") // 再点 ⇒ 去掉
            r.desk.other("Kiwi")
            r.desk.pick("answer")
            runCurrent()
            assertEquals(
                listOf(
                    mapOf(
                        "sid" to "s1",
                        "ask" to "ask-4",
                        "choice" to "answer",
                        "picks" to mapOf("q0" to mapOf("options" to listOf("q0o0"), "text" to ""), "q1" to mapOf("options" to listOf("q1o1"), "text" to "Kiwi")),
                    ),
                ),
                r.link.calls("needs-answer"),
            )
        }

    @Test
    fun `答提问：单选写了其他 ⇒ 选项清掉；没答完不交提交答案`() =
        runTest {
            val r = rig(needs("question"))
            r.desk.open()
            r.desk.toggle("q0o0")
            r.desk.other("Green")
            assertEquals(
                emptySet<String>(),
                r.desk.state.value.sheet!!
                    .picks["q0"]
                    ?.options,
            )
            r.desk.pick("answer")
            runCurrent()
            assertTrue("第二题还没答 ⇒ 不交", r.link.calls("needs-answer").isEmpty())
        }

    @Test
    fun `带不带每题的答只照那台给的 picks，不认 answer 这个 id`() =
        runTest {
            @Suppress("UNCHECKED_CAST")
            val q = golden["question"] as Map<String, Any?>

            @Suppress("UNCHECKED_CAST")
            val choices = (q["choices"] as List<Map<String, Any?>>).map { it + ("picks" to (it["id"] == "dismiss")) }
            val r = rig(needs("question") + ("ask" to q + ("choices" to choices)))
            r.desk.open()
            r.desk.pick("answer")
            runCurrent()
            assertEquals("不带 picks ⇒ 不等每题都答、不交 picks", listOf(mapOf("sid" to "s1", "ask" to "ask-4", "choice" to "answer")), r.link.calls("needs-answer"))
        }

    @Test
    fun `选项分段只照那台给的 row：批准两段 · 批计划与有题的提问一段；要附话的字后加省略`() {
        val sub = Wire.bind<NeedsAsk>(golden["approve"])!!
        val groups = choiceGroups(sub)
        assertEquals(listOf(listOf("allow", "always-0", "always-1"), listOf("deny", "deny-note", "deny-stop")), groups.map { g -> g.map { it.choice.id } })
        assertEquals(copyText("askBlock.choice.more", "label" to "拒绝并说明"), groups[1][1].label)

        val plan = choiceGroups(Wire.bind<NeedsAsk>(golden["plan"])!!)
        assertEquals(listOf(listOf("plan-auto", "plan-edits", "plan-manual", "plan-keep")), plan.map { g -> g.map { it.choice.id } })

        val q = choiceGroups(Wire.bind<NeedsAsk>(golden["question"])!!)
        assertEquals(listOf(listOf("answer", "dismiss")), q.map { g -> g.map { it.choice.id } })

        val moved = sub.copy(choices = sub.choices.map { if (it.id == "always-1") it.copy(row = NeedsChoiceRow.HOLD) else it })
        assertEquals("段只照那台给的 row，不按 id 认", listOf("always-1", "deny", "deny-note", "deny-stop"), choiceGroups(moved).last().map { it.choice.id })
    }

    @Test
    fun `选项说明：没选中的折成两行，选中的全显（一题四项各一整句时抽屉不再竖着拉长）`() {
        assertEquals(2, optionDetailLines(on = false))
        assertEquals(Int.MAX_VALUE, optionDetailLines(on = true))
    }

    @Test
    fun `要批的全文：8 行以内照全显；超了先收着、下面那颗写全文行数，点开以后不再出`() {
        assertNull(detailFold(lines = 8, open = false))
        assertEquals(40, detailFold(lines = 40, open = false))
        assertNull("点开以后全显、不再收", detailFold(lines = 40, open = true))
        assertEquals(copyText("bash.output.showAll", "n" to 40), detailExpandLabel(40))
    }
}

/** `sessions-needs` 会话那几项（夹具：照先后包成会话那一臂）。 */
internal fun sessionItems(rows: List<Map<String, Any?>?>): List<Map<String, Any?>> = rows.filterNotNull().map { mapOf("kind" to "session", "rank" to 0.0, "session" to it) }
