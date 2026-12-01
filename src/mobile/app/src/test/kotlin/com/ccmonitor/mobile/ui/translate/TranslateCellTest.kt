package com.ccmonitor.mobile.ui.translate

import androidx.compose.runtime.snapshots.Snapshot
import com.ccmonitor.mobile.core.claude.link.CoreLink
import com.ccmonitor.mobile.core.wire.gen.Alt
import com.ccmonitor.mobile.core.wire.gen.AltT
import com.ccmonitor.mobile.core.wire.gen.CellState
import com.ccmonitor.mobile.core.wire.gen.Doc
import com.ccmonitor.mobile.core.wire.gen.Failed
import com.ccmonitor.mobile.core.wire.gen.Inl
import com.ccmonitor.mobile.core.wire.gen.Lang
import com.ccmonitor.mobile.core.wire.gen.MdBlock
import com.ccmonitor.mobile.core.wire.gen.RecordCell
import com.ccmonitor.mobile.core.wire.gen.RecordCellPlugin
import com.ccmonitor.mobile.core.wire.gen.TranslateAt
import com.ccmonitor.mobile.core.wire.gen.TranslateAtT
import com.ccmonitor.mobile.core.wire.gen.TranslateCell
import com.ccmonitor.mobile.core.wire.gen.TranslateNow
import com.ccmonitor.mobile.core.wire.gen.TranslateUnit
import com.ccmonitor.mobile.ui.sessions.record.FakeCoreLink
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * 手机的译文那一格（照桌面那几条各一条）：四态怎么摆 · 切回原文只换那一块 · 推送只写变了的那几块（只那几块重组）·
 * 列表的可见项去抖交 `translate-want` ·「译」关着不交 · 读页行上带来的格。收发换替身，不连那台。
 */
@OptIn(ExperimentalCoroutinesApi::class)
class TranslateCellTest {
    private fun p(text: String) = MdBlock.P(listOf(Inl.Text(text)))

    /** 两段的一块：段界在第 1 个顶层块前。 */
    private val doc = Doc(listOf(p("one"), p("two")), listOf(1))

    private fun ready(text: String) = CellState.Ready(Alt(AltT.PROSE, listOf(p(text))))

    private val pending = CellState.Pending("夹具·在译那一句")
    private val failed = CellState.Failed(Failed("x", "夹具·原因", ""), "夹具·没译成那一句")

    private fun cell(
        id: String,
        b: Int,
        s: Int,
        state: CellState,
    ) = TranslateCell(id, TranslateAt(TranslateAtT.PROSE, b, s), state)

    /** 收发替身：记下每一问，答「开着」＋ 给定的格。 */
    private class FakeIo(
        var on: Boolean = true,
    ) : TranslateIo {
        val wants = mutableListOf<List<TranslateUnit>>()
        val sets = mutableListOf<Boolean>()
        var cells: List<TranslateCell> = emptyList()

        override suspend fun want(
            link: CoreLink,
            sid: String,
            units: List<TranslateUnit>,
        ): TranslateNow {
            wants += units
            return TranslateNow(on, Lang.ZH, cells)
        }

        override suspend fun set(
            link: CoreLink,
            sid: String,
            on: Boolean,
        ): TranslateNow {
            sets += on
            this.on = on
            return TranslateNow(on, Lang.ZH, emptyList())
        }
    }

    private val at = TranslateSid("host-1", "s1")
    private val link = FakeCoreLink()

    private fun TestScope.phone(io: TranslateIo) = TranslatePhone(backgroundScope, io)

    @Test
    fun `四态：ready 照译文排带按钮，pending · failed 原文加那一句，same 与没格照原文不带按钮`() {
        val r = compose(doc, { if (it == 0) ready("一") else null }, original = false)
        assertTrue(r.ready)
        assertEquals(listOf(p("一"), p("two")), r.doc.blocks)
        assertEquals(listOf(1), r.doc.segs)
        assertNull(r.note)

        val pd = compose(doc, { if (it == 1) pending else null }, original = false)
        assertEquals(doc, pd.doc)
        assertFalse(pd.ready)
        assertEquals("夹具·在译那一句", pd.note)
        assertFalse(pd.warn)

        val fl = compose(doc, { failed }, original = false)
        assertEquals(doc, fl.doc)
        assertEquals("夹具·没译成那一句", fl.note)
        assertTrue("没译成 ⇒ 警示色", fl.warn)

        for (none in listOf<(Int) -> CellState?>({ CellState.Same }, { null })) {
            val n = compose(doc, none, original = false)
            assertEquals(doc, n.doc)
            assertFalse(n.ready)
            assertNull(n.note)
        }
    }

    @Test
    fun `切换：点了只换那一块，切到原文照原文排、按钮照旧在；再点换回`() =
        runTest {
            val io = FakeIo().apply { cells = listOf(cell("a", 0, 0, ready("一")), cell("b", 0, 0, ready("二"))) }
            val ph = phone(io)
            val a = ph.block(at, link, "a", 0, 2)
            val b = ph.block(at, link, "b", 0, 2)
            ph.seen(at, a)
            ph.seen(at, b)
            advanceTimeBy(TranslatePhone.WANT_QUIET_MS + 1)
            runCurrent()
            val before = b.view.value
            ph.flip(at, a)
            assertTrue(a.view.value.original)
            assertTrue("别的块不动", before === b.view.value)
            val shown =
                compose(doc, {
                    a.view.value.states
                        .getOrNull(it)
                }, a.view.value.original)
            assertTrue(shown.ready)
            assertEquals(doc, shown.doc)
            ph.flip(at, a)
            assertFalse(a.view.value.original)
        }

    @Test
    fun `推送：主题的体换格之后只写那几块的样子（只那几块重组），别的块的状态一次都没写`() =
        runTest {
            val ph = phone(FakeIo())
            val a = ph.block(at, link, "a", 0, 2)
            val b = ph.block(at, link, "b", 0, 2)
            ph.apply(at, link, TranslateNow(true, Lang.ZH, listOf(cell("a", 0, 0, pending), cell("b", 0, 0, pending))))
            Snapshot.sendApplyNotifications()
            val written = mutableSetOf<Any>()
            val h = Snapshot.registerApplyObserver { changed, _ -> written.addAll(changed) }
            try {
                ph.changed(at, link, TranslateNow(true, Lang.ZH, listOf(cell("a", 0, 0, ready("一")))))
                Snapshot.sendApplyNotifications()
            } finally {
                h.dispose()
            }
            assertTrue("变了的那一块写了", a.view in written)
            assertFalse("别的块没写 ⇒ 读它的那一块不重组", b.view in written)
            assertEquals(ready("一"), a.view.value.states[0])
        }

    @Test
    fun `盯可见项：300 ms 内几块进了列表只交一次 translate-want，带的正是看着的那几块；离开了的不带`() =
        runTest {
            val io = FakeIo()
            val ph = phone(io)
            val a = ph.block(at, link, "a", 0, 2)
            val b = ph.block(at, link, "b", 3, 1)
            val c = ph.block(at, link, "c", 0, 1)
            ph.seen(at, a)
            advanceTimeBy(TranslatePhone.WANT_QUIET_MS - 50)
            ph.seen(at, b)
            ph.seen(at, c)
            ph.gone(at, c)
            advanceTimeBy(TranslatePhone.WANT_QUIET_MS - 1)
            runCurrent()
            assertTrue("还没静够 ⇒ 不交", io.wants.isEmpty())
            advanceTimeBy(2)
            runCurrent()
            assertEquals(1, io.wants.size)
            assertEquals(
                listOf(TranslateUnit("a", TranslateAt(TranslateAtT.PROSE, 0, 0)), TranslateUnit("a", TranslateAt(TranslateAtT.PROSE, 0, 1)), TranslateUnit("b", TranslateAt(TranslateAtT.PROSE, 3, 0))),
                io.wants.single(),
            )
        }

    @Test
    fun `「译」关着：看着的块变了也不交 translate-want；点了「译」⇒ translate-set 开、看着的交一遍`() =
        runTest {
            val io = FakeIo(on = false)
            val ph = phone(io)
            ph.apply(at, link, TranslateNow(false, Lang.ZH, emptyList()))
            val a = ph.block(at, link, "a", 0, 1)
            ph.seen(at, a)
            advanceTimeBy(TranslatePhone.WANT_QUIET_MS * 3)
            runCurrent()
            assertTrue(io.wants.isEmpty())
            assertFalse(a.view.value.on)
            ph.toggle(at, link)
            advanceTimeBy(TranslatePhone.WANT_QUIET_MS + 1)
            runCurrent()
            assertEquals(listOf(true), io.sets)
            assertEquals(listOf(listOf(TranslateUnit("a", TranslateAt(TranslateAtT.PROSE, 0, 0)))), io.wants)
            assertTrue(a.view.value.on)
        }

    @Test
    fun `读页行上带来的格：只认 translate 的那几格，带了 ⇒ 那台「译」开着，照格摆`() =
        runTest {
            val ph = phone(FakeIo())
            val a = ph.block(at, link, "a", 0, 2)
            assertFalse(a.view.value.on)
            ph.rows(at, link, mapOf("a" to listOf(RecordCell(RecordCellPlugin.TRANSLATE, listOf(cell("a", 0, 1, CellState.Same))))))
            assertTrue(ph.on(at, link).value == true)
            assertEquals(listOf(null, CellState.Same), a.view.value.states)
        }

    @Test
    fun `行上的格同一份只吃一次：往后读页带来的整张表不把旧格盖回后来推的`() =
        runTest {
            val ph = phone(FakeIo())
            val a = ph.block(at, link, "a", 0, 1)
            val rows = mapOf("a" to listOf(RecordCell(RecordCellPlugin.TRANSLATE, listOf(cell("a", 0, 0, pending)))))
            ph.rows(at, link, rows)
            ph.changed(at, link, TranslateNow(true, Lang.ZH, listOf(cell("a", 0, 0, ready("一")))))
            ph.rows(at, link, rows + ("b" to emptyList()))
            assertEquals(ready("一"), a.view.value.states[0])
        }

    @Test
    fun `关着时又接上：问一次开没开（不带块），别处开了就照开`() =
        runTest {
            val io = FakeIo(on = false)
            val ph = phone(io)
            ph.apply(at, link, TranslateNow(false, Lang.ZH, emptyList()))
            val a = ph.block(at, link, "a", 0, 1)
            ph.seen(at, a)
            advanceTimeBy(TranslatePhone.WANT_QUIET_MS * 2)
            runCurrent()
            assertTrue(io.wants.isEmpty())
            io.on = true
            ph.resync(at, link)
            advanceTimeBy(TranslatePhone.WANT_QUIET_MS + 1)
            runCurrent()
            assertEquals("关着那一问不带块", emptyList<TranslateUnit>(), io.wants.first())
            assertTrue(a.view.value.on)
            advanceTimeBy(TranslatePhone.WANT_QUIET_MS + 1)
            runCurrent()
            assertEquals("知道开了 ⇒ 看着的块交一遍", listOf(TranslateUnit("a", TranslateAt(TranslateAtT.PROSE, 0, 0))), io.wants.last())
        }

    @Test
    fun `一块离开列表又回来：不再留着它，切到原文了没照旧`() =
        runTest {
            val ph = phone(FakeIo())
            val a = ph.block(at, link, "a", 0, 1)
            ph.seen(at, a)
            ph.flip(at, a)
            ph.gone(at, a)
            val back = ph.block(at, link, "a", 0, 1)
            assertFalse("离开了就不留那一份", back === a)
            assertTrue(back.view.value.original)
        }

    @Test
    fun `换了目标语言：旧语言的格作废`() =
        runTest {
            val ph = phone(FakeIo())
            val a = ph.block(at, link, "a", 0, 1)
            ph.apply(at, link, TranslateNow(true, Lang.ZH, listOf(cell("a", 0, 0, ready("一")))))
            ph.apply(at, link, TranslateNow(true, Lang.EN, emptyList()))
            assertEquals(listOf<CellState?>(null), a.view.value.states)
        }

    @Test
    fun `四条问都不带 machine：问哪台只照信封（这条链接就是那台）`() =
        runTest {
            val asked = FakeCoreLink()
            RealTranslateIo.want(asked, "s1", listOf(TranslateUnit("a", TranslateAt(TranslateAtT.PROSE, 0, 0))))
            RealTranslateIo.set(asked, "s1", true)
            RealTranslateIo.langRead(asked)
            RealTranslateIo.langSet(asked, Lang.EN)
            assertEquals(
                listOf("translate-want", "translate-set", "translate-lang-read", "translate-lang-set"),
                asked.calls.map { it.first },
            )
            for ((cmd, args) in asked.calls) assertFalse("$cmd 的入参不带 machine：$args", args.orEmpty().containsKey("machine"))
            assertEquals(mapOf("sid" to "s1", "on" to true), asked.calls("translate-set").single())
            assertEquals(mapOf("lang" to "en"), asked.calls("translate-lang-set").single())
        }
}
