package com.ccmonitor.mobile.ui.sessions.bar

import com.ccmonitor.mobile.core.claude.link.EMPTY_BOOK
import com.ccmonitor.mobile.core.claude.link.GroupsFace
import com.ccmonitor.mobile.core.wire.gen.BarRow
import com.ccmonitor.mobile.core.wire.gen.FleetLines
import com.ccmonitor.mobile.core.wire.gen.SessionBook
import com.ccmonitor.mobile.core.wire.gen.Tone
import com.ccmonitor.mobile.link.CoreResident
import com.ccmonitor.mobile.link.Problem
import com.ccmonitor.mobile.ssh.HostName
import com.ccmonitor.mobile.ui.Faces
import com.ccmonitor.mobile.ui.sessions.history.HostBar
import com.ccmonitor.mobile.ui.sessions.history.HostPart
import com.ccmonitor.mobile.ui.sessions.history.Slice
import com.ccmonitor.mobile.ui.sessions.record.liveSeat
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * 会话栏屏：几台的组片经真核心合（`face_core::groups::merge` → `bar::lay`），屏上照合好的那一份 `bar` 摆；收展只在屏上。
 * 夹具照 `groups-here` 回包的形状手拼（结构夹具，不取自真机器）。
 */
class BarViewTest {
    private val table = listOf(HostName("h1", "devbox"), HostName("h2", "gpu"))

    /** `groups-here` 回包里一条会话：在哪几组 · 固定 · rank · 起始时刻 · 最后活动。 */
    private fun member(
        sid: String,
        groups: List<String> = emptyList(),
        pinned: Boolean = false,
        rank: String? = null,
        started: Long? = null,
        at: Long = 1L,
        face: String = "ended",
    ) = buildMap {
        put("sid", sid)
        put("groups", groups)
        put("pinned", pinned)
        put("face", Faces.raw[face])
        put("facts", mapOf("title" to "标题 $sid", "cwd" to "/w", "record" to null, "account" to null, "bg" to false, "at" to at))
        rank?.let { put("rank", it) }
        started?.let { put("started", it) }
    }

    private fun group(
        id: String,
        name: String,
        parent: String? = null,
    ) = buildMap {
        put("id", id)
        put("name", name)
        put("made", 1L)
        put("named", 1L)
        parent?.let { put("parent", it) }
    }

    private fun slice(
        groups: List<Map<String, Any?>>,
        members: List<Map<String, Any?>>,
    ) = mapOf("groups" to groups, "members" to members)

    private fun part(
        id: String,
        raw: Any?,
        book: SessionBook = EMPTY_BOOK,
        bar: HostBar? = null,
    ) = HostPart(id, id, emptyList(), emptyList(), bar, null, truncated = false, loading = false, slice = raw?.let { Slice(it, emptyMap(), book) })

    private fun tabs(lines: List<BarLine>) = lines.map { l -> if (l is BarLine.Tab) "${l.hostId}/${l.sid}" else "[${(l as BarLine.Head).id}]" }

    private fun h1(at: Long = 1L) =
        slice(
            listOf(group("g1", "开发")),
            listOf(
                member("a", listOf("g1"), rank = "V", at = at),
                member("b", started = 5L, at = at * 3),
                member("c", pinned = true, at = at * 2),
            ),
        )

    private fun h2(at: Long = 1L) = slice(listOf(group("g1", "开发")), listOf(member("d", listOf("g1"), rank = "F", at = at)))

    @Test
    fun `屏上的行与核心合出的 bar 逐项相等：固定置顶 · 组落在最前那位组员处 · 没 rank 的在后；换最后活动先后不变`() {
        val parts = listOf(part("h1", h1()), part("h2", h2()))
        val ui = barView(parts, table, null)
        val core = GroupsFace.of(parts.map { it.hostId to it.slice!!.raw }, CoreResident::groupsMerge).bar
        assertEquals(
            "同台 · 同 sid · 同缩进，一行不差",
            core.map { r ->
                when (r) {
                    is BarRow.Tab -> "${r.origin}/${r.sid}@${r.indent}"
                    is BarRow.Group -> "[${r.id}]@${r.indent}"
                }
            },
            ui.lines.map { l -> (if (l is BarLine.Tab) "${l.hostId}/${l.sid}" else "[${(l as BarLine.Head).id}]") + "@${l.indent}" },
        )
        assertEquals(listOf("h1/c", "[g1]", "h2/d", "h1/a", "h1/b"), tabs(ui.lines))
        val later = barView(listOf(part("h1", h1(at = 900L)), part("h2", h2(at = 5L))), table, null)
        assertEquals("最后活动变了，先后不变", tabs(ui.lines), tabs(later.lines))
    }

    @Test
    fun `组头：名字 · 计数照合好的那一组；固定照那一格`() {
        val ui = barView(listOf(part("h1", h1())), table, null)
        val head = ui.lines.filterIsInstance<BarLine.Head>().single()
        assertEquals("开发", head.title)
        assertFalse(head.hidden)
        assertFalse("用户组缺省展开", head.folded)
        val tabs = ui.lines.filterIsInstance<BarLine.Tab>()
        assertEquals(listOf("c"), tabs.filter { it.pinned }.map { it.sid })
        assertEquals("标题照 facts.title", "标题 a", tabs.single { it.sid == "a" }.title)
    }

    @Test
    fun `嵌套组：子组头多缩一格；收父组 ⇒ 子组头与组员都不画；收展缺省照那一行的 folded、点过的反着`() {
        val raw =
            slice(
                listOf(group("g1", "外"), group("g2", "里", parent = "g1"), group("hidden", "藏着的")),
                listOf(member("x", listOf("g2"), rank = "A"), member("y", listOf("g1"), rank = "B"), member("z", listOf("hidden"), rank = "C")),
            )
        val lines = barView(listOf(part("h1", raw)), table, null).lines
        assertEquals(listOf("[g1]@0", "[g2]@1", "h1/x@2", "h1/y@1", "[hidden]@0", "h1/z@1"), lines.map { l -> tabs(listOf(l)).single() + "@${l.indent}" })
        val hidden = lines.filterIsInstance<BarLine.Head>().single { it.id == "hidden" }
        assertTrue("隐藏组那一行核心标着收", hidden.folded)
        assertTrue(hidden.hidden)
        assertEquals("缺省：隐藏组收着，别的展开", listOf("[g1]", "[g2]", "h1/x", "h1/y", "[hidden]"), tabs(shownLines(lines, emptySet())))
        assertEquals("收父组 ⇒ 整棵不画", listOf("[g1]", "[hidden]"), tabs(shownLines(lines, setOf("g1"))))
        assertTrue(shownLines(lines, setOf("g1")).filterIsInstance<BarLine.Head>().first().folded)
        assertEquals("点过隐藏组 ⇒ 展开", listOf("[g1]", "[g2]", "h1/x", "h1/y", "[hidden]", "h1/z"), tabs(shownLines(lines, setOf("hidden"))))
        assertEquals("只收子组 ⇒ 父组底下别的照画", listOf("[g1]", "[g2]", "h1/y", "[hidden]"), tabs(shownLines(lines, setOf("g2"))))
    }

    @Test
    fun `机器标签只照 machine 那一格、字是机器表名字；只一台 ⇒ 不带`() {
        val two = barView(listOf(part("h1", h1()), part("h2", h2())), table, null).lines.filterIsInstance<BarLine.Tab>()
        assertEquals("gpu", two.single { it.sid == "d" }.machineTag)
        assertEquals("devbox", two.single { it.sid == "a" }.machineTag)
        val one = barView(listOf(part("h1", h1())), table, null).lines.filterIsInstance<BarLine.Tab>()
        assertTrue("栏只跨一台 ⇒ 都不带", one.all { it.machineTag == null })
    }

    @Test
    fun `脸 · 未读照会话簿：簿里有 ⇒ 簿那一张；没有 ⇒ 成品那一张；未读簿里没有 ⇒ 不出`() {
        val live = Faces.of("live-needs-you-tmux")
        val book = EMPTY_BOOK.copy(live = mapOf("a" to liveSeat("a", live)), unread = mapOf("a" to "3"))
        val ui = barView(listOf(part("h1", h1(), book)), table, null).lines.filterIsInstance<BarLine.Tab>()
        val a = ui.single { it.sid == "a" }
        assertEquals("簿里有它 ⇒ 簿那一张", live.name, a.status.text)
        assertEquals(live.dot, a.dot)
        assertEquals("3", a.unread)
        val b = ui.single { it.sid == "b" }
        assertEquals("簿里没有它 ⇒ 成品那一张", Faces.of("ended").name, b.status.text)
        assertNull(b.unread)
    }

    @Test
    fun `一行都没有：有台还没答组 ⇒ 骨架；各台都有结局 ⇒ 核心首屏那一句`() {
        val face = FleetLines("空栏一句", "", "", true)
        val waiting = barView(listOf(part("h1", null)), table, face)
        assertTrue(waiting.skeleton)
        assertNull(waiting.empty)
        val down = barView(listOf(part("h1", null, bar = HostBar("h1", Problem("断着", ""), Tone.OFFLINE))), table, face)
        assertFalse("断着的那台有条 ⇒ 不算在等", down.skeleton)
        assertEquals(face, down.empty)
        val none = barView(listOf(part("h1", slice(emptyList(), emptyList()))), table, face)
        assertFalse(none.skeleton)
        assertEquals(face, none.empty)
        assertTrue("机器表还没读到 ⇒ 骨架", barView(emptyList(), table, face).skeleton)
        val noFace = barView(listOf(part("h1", slice(emptyList(), emptyList()))), table, null)
        assertTrue("首屏那一句还没交 ⇒ 当在读、不留白屏", noFace.skeleton)
        assertNull(noFace.empty)
        val busy = HostBar("h1", Problem("正在更新", ""), Tone.BUSY, progress = true)
        assertTrue("那台条在忙着装 / 更新、组还没答 ⇒ 还在等", barView(listOf(part("h1", null, bar = busy)), table, face).skeleton)
    }
}
