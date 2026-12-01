package com.ccmonitor.mobile.ui.screens

import com.ccmonitor.mobile.core.claude.link.ScreenTap
import com.ccmonitor.mobile.core.copy.copyText
import com.ccmonitor.mobile.core.ui.feedback.Notice
import com.ccmonitor.mobile.core.wire.gen.ScreenList
import com.ccmonitor.mobile.core.wire.gen.ScreenRow
import com.ccmonitor.mobile.link.Problem
import com.ccmonitor.mobile.ssh.HostName
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/**
 * 屏幕页（同桌面那一格的判据那几条）：读口与画面都换成假的；主线程按 `Main.immediate` 那样当场跑。
 */
@OptIn(ExperimentalCoroutinesApi::class)
class ScreensViewModelTest {
    private val main = UnconfinedTestDispatcher()

    @Before
    fun setUp() = Dispatchers.setMain(main)

    @After
    fun tearDown() = Dispatchers.resetMain()

    private fun row(
        screen: String,
        held: Boolean = false,
    ) = ScreenRow(screen, 900, 1280, 800, "1280×800", "", held, 0)

    /** 假的读口：每台的答由判据给（还没给 ⇒ 挂着）；记下每一问。 */
    private class Reads : ScreensReads {
        override val machines = MutableStateFlow(listOf(HostName("h1", "box1"), HostName("h2", "box2")))
        val asked = mutableListOf<String>()
        val answers = HashMap<String, CompletableDeferred<Ask<ScreenList>>>()
        val pushes = HashMap<String, MutableSharedFlow<Unit>>()
        val taps = mutableListOf<Opened>()
        var giveAnswer: Ask<Unit> = Ask.Got(Unit)
        val gave = mutableListOf<String>()
        var tapAnswer: (Opened) -> Ask<ScreenTap> = { Ask.Got(it.tap) }

        class Opened(
            val host: String,
            val screen: String,
            val hold: Boolean,
            val end: (String?) -> Unit,
        ) {
            val tap =
                object : ScreenTap {
                    override fun write(piece: ByteArray) = true

                    override fun consumed(n: Int) = Unit

                    override fun close() = Unit
                }
        }

        fun answer(
            host: String,
            vararg rows: ScreenRow,
        ) {
            answers.getValue(host).complete(Ask.Got(ScreenList(rows.toList())))
        }

        fun fail(
            host: String,
            said: String,
        ) {
            answers.getValue(host).complete(Ask.Down(Problem(said, "")))
        }

        override suspend fun list(hostId: String): Ask<ScreenList> {
            asked += hostId
            val d = CompletableDeferred<Ask<ScreenList>>()
            answers[hostId] = d
            return d.await()
        }

        override suspend fun give(
            hostId: String,
            screen: String,
        ): Ask<Unit> {
            gave += screen
            return giveAnswer
        }

        override fun changed(hostId: String): Flow<Unit> = pushes.getOrPut(hostId) { MutableSharedFlow(extraBufferCapacity = 8) }

        override suspend fun tap(
            hostId: String,
            screen: String,
            hold: Boolean,
            bytes: (ByteArray) -> Unit,
            credit: () -> Unit,
            end: (String?) -> Unit,
        ): Ask<ScreenTap> {
            val o = Opened(hostId, screen, hold, end)
            taps += o
            return tapAnswer(o)
        }
    }

    /** 假的画面：记下开 · 收；连上 · 断了由判据按。 */
    private class Pics : Pictures {
        val opened = mutableListOf<Pair<Int, Boolean>>()
        val dropped = mutableListOf<Int>()
        val events = HashMap<Int, PictureEvents>()

        override fun open(
            id: Int,
            viewOnly: Boolean,
            events: PictureEvents,
        ) {
            opened += id to viewOnly
            this.events[id] = events
        }

        override fun tapped(
            id: Int,
            tap: ScreenTap?,
            said: String?,
        ) = Unit

        override fun credited(id: Int) = Unit

        override fun received(
            id: Int,
            bytes: ByteArray,
        ) = Unit

        override fun streamEnded(
            id: Int,
            said: String?,
        ) = Unit

        override fun viewOnly(
            id: Int,
            on: Boolean,
        ) = Unit

        override fun drop(id: Int) {
            dropped += id
        }

        fun last() = opened.last().first

        fun live() = opened.map { it.first } - dropped.toSet()
    }

    private fun opened(
        reads: Reads = Reads(),
        pics: Pics = Pics(),
    ): Triple<ScreensViewModel, Reads, Pics> {
        val vm = ScreensViewModel(reads, pics)
        vm.open()
        return Triple(vm, reads, pics)
    }

    private fun notices(vm: ScreensViewModel): MutableList<Notice> {
        val got = mutableListOf<Notice>()
        TestScope(main).launch { vm.notices.collect { got += it } }
        return got
    }

    @Test
    fun `两台各一组、照机器表的先后；还没答是骨架，答了照摆，空的说没有`() {
        val (vm, reads) = opened()
        assertEquals(listOf("h1", "h2"), vm.groups.value.map { it.hostId })
        assertTrue("还没答 ⇒ 骨架", vm.groups.value.all { it.rows == null && it.down == null })
        reads.answer("h1", row("s1"), row("s2"))
        reads.answer("h2")
        assertEquals(
            listOf("s1", "s2"),
            vm.groups.value[0]
                .rows
                ?.map { it.row.screen },
        )
        assertEquals(emptyList<RowFace>(), vm.groups.value[1].rows)
        assertNull(vm.groups.value[1].down)
    }

    @Test
    fun `一台没答：那一组是那一句，另一台照画；答过再问没答，那一句与上次那几行同时在`() {
        val (vm, reads) = opened()
        reads.fail("h1", "box1 离线")
        reads.answer("h2", row("s9"))
        assertEquals("box1 离线", vm.groups.value[0].down)
        assertEquals(
            listOf("s9"),
            vm.groups.value[1]
                .rows
                ?.map { it.row.screen },
        )
        reads.pushes.getValue("h2").tryEmit(Unit)
        reads.fail("h2", "box2 没答")
        assertEquals("box2 没答", vm.groups.value[1].down)
        assertEquals(
            listOf("s9"),
            vm.groups.value[1]
                .rows
                ?.map { it.row.screen },
        )
    }

    @Test
    fun `那台推 changed 只重问那一台；机器表多一台问它一次`() {
        val (vm, reads) = opened()
        reads.answer("h1")
        reads.answer("h2")
        reads.asked.clear()
        reads.pushes.getValue("h2").tryEmit(Unit)
        assertEquals(listOf("h2"), reads.asked)
        reads.answer("h2", row("s3"))
        assertEquals(
            listOf("s3"),
            vm.groups.value[1]
                .rows
                ?.map { it.row.screen },
        )
        reads.machines.value = reads.machines.value + HostName("h3", "box3")
        assertEquals(listOf("h2", "h3"), reads.asked)
    }

    @Test
    fun `选一行开不带 hold 的流、连接中；连上是只看`() {
        val (vm, reads, pics) = opened()
        reads.answer("h1", row("s1"))
        vm.pick("h1" to row("s1"))
        assertEquals(false, reads.taps.single().hold)
        assertEquals(CellState.CONNECTING, vm.cell.value?.state)
        assertEquals("只看的画面不送键鼠", true, pics.opened.single().second)
        pics.events.getValue(pics.last()).connected()
        assertEquals(CellState.VIEWING, vm.cell.value?.state)
    }

    @Test
    fun `接手：另开带 hold 的，连上之后才收旧的；行上一枚接手中；交回再开不带 hold 的`() {
        val (vm, reads, pics) = opened()
        reads.answer("h1", row("s1"))
        vm.pick("h1" to row("s1"))
        val first = pics.last()
        pics.events.getValue(first).connected()
        vm.take()
        val second = pics.last()
        assertEquals(true, reads.taps.last().hold)
        assertTrue("新的没连上之前旧的不收", first !in pics.dropped)
        pics.events.getValue(second).connected()
        assertEquals(listOf(first), pics.dropped)
        assertEquals(CellState.HOLDING, vm.cell.value?.state)
        assertEquals(
            Held.MINE,
            vm.groups.value[0]
                .rows
                ?.single()
                ?.held,
        )
        vm.handBack()
        assertEquals(false, reads.taps.last().hold)
    }

    @Test
    fun `带 hold 被拒：旧的那条照看、出一条提示`() {
        val (vm, reads, pics) = opened()
        val got = notices(vm)
        reads.answer("h1", row("s1"))
        vm.pick("h1" to row("s1"))
        val first = pics.last()
        pics.events.getValue(first).connected()
        vm.take()
        reads.taps.last().end("屏 s1 已有人接手")
        pics.events.getValue(pics.last()).ended()
        assertEquals(listOf(first), pics.live())
        assertEquals(CellState.VIEWING, vm.cell.value?.state)
        assertEquals(copyText("screensView.cell.switchFailed"), got.single().text)
        assertEquals("屏 s1 已有人接手", got.single().detail)
    }

    @Test
    fun `别处持有：接手置灰、状态是别处接手中、行上一枚别处接手中`() {
        val (vm, reads, pics) = opened()
        reads.answer("h1", row("s1", held = true))
        vm.pick("h1" to row("s1", held = true))
        pics.events.getValue(pics.last()).connected()
        assertEquals(CellState.ELSEWHERE, vm.cell.value?.state)
        assertNotNull(vm.cell.value?.takeOff)
        assertEquals(
            Held.ELSEWHERE,
            vm.groups.value[0]
                .rows
                ?.single()
                ?.held,
        )
        val before = reads.taps.size
        vm.take()
        assertEquals("置灰时按了不开流", before, reads.taps.size)
    }

    @Test
    fun `截图给 agent 发 give；后端拒了照它那一句出提示`() {
        val (vm, reads) = opened()
        val got = notices(vm)
        reads.answer("h1", row("s1"))
        vm.pick("h1" to row("s1"))
        vm.give()
        assertEquals(listOf("s1"), reads.gave)
        assertEquals(copyText("screensView.cell.given"), got.last().text)
        reads.giveAnswer = Ask.Down(Problem("屏 s1 无主人会话 · 截图未投出", ""))
        vm.give()
        assertEquals("屏 s1 无主人会话 · 截图未投出", got.last().text)
    }

    @Test
    fun `断了：未连接、盖层是那一句，不自动重连；按重连才多开一次`() {
        val (vm, reads, pics) = opened()
        reads.answer("h1", row("s1"))
        vm.pick("h1" to row("s1"))
        pics.events.getValue(pics.last()).connected()
        reads.taps.last().end("屏 s1 的连接已结束")
        pics.events.getValue(pics.last()).ended()
        assertEquals(CellState.ENDED, vm.cell.value?.state)
        assertEquals("屏 s1 的连接已结束", vm.cell.value?.ended)
        assertEquals(1, reads.taps.size)
        vm.reconnect()
        assertEquals(2, reads.taps.size)
    }

    @Test
    fun `开不成（那台没通）：那一句上盖层`() {
        val reads = Reads().apply { tapAnswer = { Ask.Down(Problem("box1 离线", "")) } }
        val (vm, _, pics) = opened(reads)
        reads.answer("h1", row("s1"))
        vm.pick("h1" to row("s1"))
        pics.events.getValue(pics.last()).ended()
        assertEquals("box1 离线", vm.cell.value?.ended)
    }

    @Test
    fun `选中的屏从名单里没了 · 回名单 · 离页：流收、回到名单`() {
        val (vm, reads, pics) = opened()
        reads.answer("h1", row("s1"))
        vm.pick("h1" to row("s1"))
        reads.pushes.getValue("h1").tryEmit(Unit)
        reads.answer("h1")
        assertNull(vm.cell.value)
        assertEquals(pics.opened.map { it.first }, pics.dropped)
        reads.pushes.getValue("h1").tryEmit(Unit)
        reads.answer("h1", row("s2"))
        vm.pick("h1" to row("s2"))
        vm.pick(null)
        assertNull(vm.cell.value)
        vm.pick("h1" to row("s2"))
        vm.close()
        assertEquals(emptyList<Int>(), pics.live())
    }
}
