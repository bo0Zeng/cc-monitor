package com.ccmonitor.mobile.ui.settings

import com.ccmonitor.mobile.core.claude.link.Reply
import com.ccmonitor.mobile.core.copy.copyText
import com.ccmonitor.mobile.core.wire.gen.Failed
import com.ccmonitor.mobile.core.wire.gen.LinkLine
import com.ccmonitor.mobile.core.wire.gen.MachineStateKind
import com.ccmonitor.mobile.link.Fetched
import com.ccmonitor.mobile.ui.sessions.record.FakeCoreLink
import com.ccmonitor.mobile.ui.sessions.record.machineOf
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * 设置 ·「插件」页：摆当前那台那一列（矩阵 `columns[0]`）、开关照格的 `next`、拨开关交 `features-set`（off 照格的 `next` 加减这一格）、
 * 结局三态（成 ⇒ 重问 · 拒 ⇒ 那一句 · 不知道 ⇒ 那一句且重问）、重启先问会打断什么（有才确认）再交核心重启。每格那一句 · 关不关得掉都是那台写好的，这里只照摆。
 */
@OptIn(ExperimentalCoroutinesApi::class)
class PluginsBoardTest {
    private fun cell(
        name: String,
        state: String,
        tier: String = "optional",
        next: Boolean = state != "off",
    ) = mapOf("name" to name, "title" to "后端·显示名·$name", "tier" to tier, "next" to next, "state" to state, "said" to "后端·$name·$state")

    private fun matrix(
        vararg cells: Map<String, Any?>,
        said: String? = null,
    ) = mapOf("columns" to listOf(mapOf("machine" to "本机", "said" to said, "cells" to cells.toList()), mapOf("machine" to "别台", "cells" to emptyList<Any>())))

    private var matrixNow: Map<String, Any?> = matrix(cell("sessions", "on", "core"), cell("files", "on"), cell("plan", "off"))

    /** 只读的替身：矩阵答 [matrixNow]，会打断什么答空（拨开关那几条用 [fileLink]）。 */
    private fun link() =
        FakeCoreLink().also { l ->
            l.answer = { cmd, _ ->
                when (cmd) {
                    "features-matrix" -> Reply.Ok(matrixNow)
                    "machine-interrupts" -> Reply.Ok(mapOf("relayedSessions" to 0, "relayedMaybe" to 0, "liveStreams" to 0, "forwards" to 0, "rows" to emptyList<Any>()))
                    else -> Reply.LinkDown
                }
            }
        }

    private fun PluginsBoard.rows() = state.value.rows()

    private fun PluginsBoard.row(name: String) = rows().first { it.name == name }

    private fun PluginsBoard.confirmLabels() = state.value.confirm?.map { it.label }

    private val restarts = mutableListOf<Unit>()
    private var restartSaid: String? = null

    private fun TestScope.open(l: FakeCoreLink): PluginsBoard {
        val b =
            PluginsBoard(l, "devbox", backgroundScope) {
                restarts += Unit
                restartSaid
            }
        runCurrent()
        return b
    }

    @Test
    fun `进来读一次矩阵，只摆当前那台那一列的可选插件：先后 · 那一句照那台的，内核不画`() =
        runTest {
            val l = link()
            val b = open(l)
            assertEquals(1, l.calls("features-matrix").size)
            val rows = b.rows()
            assertEquals("内核一直在、不在此列（同桌面插件页）", listOf("files", "plan"), rows.map { it.name })
            assertEquals(listOf(true, false), rows.map { it.on })
            assertEquals("主字照那一格的 title（后端填好），登记名只当键", listOf("后端·显示名·files", "后端·显示名·plan"), rows.map { it.title })
            assertEquals(listOf("后端·files·on", "后端·plan·off"), rows.map { it.sub })
            assertFalse(b.state.value.pending)
        }

    @Test
    fun `读着 · 读不出 · 那一列说不清 · 文件读不懂`() =
        runTest {
            val l = link()
            l.state.value = LinkLine.Up(1L, machineOf(MachineStateKind.CONNECTING))
            l.answer = { _, _ -> Reply.TimedOut("t-said", "t-detail") }
            val b = open(l)
            val failed = b.state.value.column as Fetched.Failed
            assertEquals("t-said", failed.problem.text)
            matrixNow = matrix(said = "后端·要更新")
            l.answer = { _, _ -> Reply.Ok(matrixNow) }
            b.reload()
            runCurrent()
            assertEquals("后端·要更新", b.state.value.columnSaid)
            assertTrue("说不清的那一列没有行", b.rows().isEmpty())
            matrixNow = matrix(cell("files", "on"), said = "后端·读不懂")
            b.reload()
            runCurrent()
            assertEquals("后端·读不懂", b.state.value.columnSaid)
            assertEquals(listOf("files"), b.rows().map { it.name })
        }

    @Test
    fun `gap 那一格：照开着、标成缺东西`() =
        runTest {
            matrixNow = matrix(mapOf("name" to "screens", "title" to "后端·显示名·screens", "tier" to "optional", "next" to true, "state" to "gap", "code" to "no_display", "said" to "后端·缺显示"))
            val b = open(link())
            val r = b.rows().single()
            assertTrue(r.on)
            assertTrue(r.gap)
            assertEquals("后端·缺显示", r.sub)
        }

    /** 替身那台：跑着的照 [running]，文件里那一份（格的 `next`）照 [file]；写 ⇒ 只改文件里那一份（同桌面判据的替身）。 */
    private val running = linkedMapOf("files" to true, "plan" to false)
    private val file = linkedMapOf("files" to true, "plan" to false)

    private fun fileMatrix() =
        matrix(
            cell("sessions", "on", "core"),
            *running.keys.map { n -> cell(n, if (running.getValue(n)) "on" else "off", next = file.getValue(n)) }.toTypedArray(),
        )

    private fun wrote(args: Map<String, Any?>?): Reply {
        val off = args?.get("off") as List<*>
        file.keys.forEach { file[it] = it !in off }
        return Reply.Ok(mapOf("said" to "后端·已写入"))
    }

    private fun fileLink(set: (Map<String, Any?>?) -> Reply = { a -> wrote(a) }) =
        FakeCoreLink().also { l ->
            l.answer = { cmd, args ->
                when (cmd) {
                    "features-matrix" -> Reply.Ok(fileMatrix())
                    "features-set" -> set(args)
                    "machine-interrupts" -> Reply.Ok(mapOf("relayedSessions" to 0, "relayedMaybe" to 0, "liveStreams" to 0, "forwards" to 0, "rows" to emptyList<Any>()))
                    else -> Reply.LinkDown
                }
            }
        }

    @Test
    fun `读回的 next 跟跑着的不一样（这一页没拨过）：开关照 next、副字说重启后怎样、条出现`() =
        runTest {
            file["files"] = false
            file["plan"] = true
            val b = open(fileLink())
            assertFalse(b.row("files").on)
            assertTrue(b.row("plan").on)
            assertEquals(copyText("featuresPage.cell.willOff"), b.row("files").sub)
            assertEquals(copyText("featuresPage.cell.willOn"), b.row("plan").sub)
            assertTrue(b.state.value.pending)
        }

    @Test
    fun `先关 a 再关 b：第二笔的 off 照读回的 next，含 a 与 b`() =
        runTest {
            running["plan"] = true
            file["plan"] = true
            val l = fileLink()
            val b = open(l)
            b.toggle("files", false)
            runCurrent()
            b.toggle("plan", false)
            runCurrent()
            assertEquals(listOf<Map<String, Any?>?>(mapOf("off" to listOf("files")), mapOf("off" to listOf("files", "plan"))), l.calls("features-set"))
        }

    @Test
    fun `拨关一个：off 是 next 关着的加它，写成重问矩阵照读回的摆；拨开另一个 off 照读回的；拨回跑着的样子条消`() =
        runTest {
            val l = fileLink()
            val b = open(l)
            b.toggle("files", false)
            runCurrent()
            assertEquals(listOf<Map<String, Any?>?>(mapOf("off" to listOf("files", "plan"))), l.calls("features-set"))
            assertEquals("写成 ⇒ 重问矩阵", 2, l.calls("features-matrix").size)
            assertTrue(b.state.value.pending)
            assertEquals(copyText("featuresPage.cell.willOff"), b.row("files").sub)
            assertFalse(b.row("files").on)
            b.toggle("plan", true)
            runCurrent()
            assertEquals(mapOf("off" to listOf("files")), l.calls("features-set")[1])
            assertEquals(copyText("featuresPage.cell.willOn"), b.row("plan").sub)
            b.toggle("files", true)
            runCurrent()
            assertEquals(mapOf("off" to emptyList<String>()), l.calls("features-set")[2])
            assertEquals("拨回跑着的样子 ⇒ 那一行副字回到格的那一句", "后端·files·on", b.row("files").sub)
            assertTrue("plan 还对不上", b.state.value.pending)
            b.toggle("plan", false)
            runCurrent()
            assertEquals(mapOf("off" to listOf("plan")), l.calls("features-set").last())
            assertFalse("再没有对不上的 ⇒ 条消", b.state.value.pending)
            assertEquals(listOf("后端·files·on", "后端·plan·off"), b.rows().map { it.sub })
        }

    @Test
    fun `一次一笔：写着那一笔时拨的那一颗停在拨后的位置，再拨不交`() =
        runTest {
            val l = fileLink()
            val b = open(l)
            b.toggle("files", false)
            // 交出去之前（回包未到）：那一颗停在拨后的位置，再拨不交。
            assertTrue(b.state.value.writing)
            assertFalse(b.row("files").on)
            b.toggle("plan", true)
            runCurrent()
            assertEquals(1, l.calls("features-set").size)
            assertFalse(b.state.value.writing)
        }

    @Test
    fun `写其实成了、只是没等到回话：那一句照留，开关照重问读回的 next、条出来`() =
        runTest {
            val b =
                open(
                    fileLink { a ->
                        wrote(a)
                        Reply.TimedOut("t-没等到", "t-detail")
                    },
                )
            b.toggle("files", false)
            runCurrent()
            assertEquals("t-没等到", b.row("files").unsure)
            assertFalse("读回的 next 已关 ⇒ 开关照它", b.row("files").on)
            assertTrue(b.state.value.pending)
        }

    @Test
    fun `回了却认不出（回包缺格）：算不知道，不当成也不当拒`() =
        runTest {
            val l = fileLink { Reply.Ok(mapOf("别的" to 1)) }
            val b = open(l)
            b.toggle("files", false)
            runCurrent()
            assertNotNull(b.row("files").unsure)
            assertNull(b.row("files").refused)
            assertEquals("不知道 ⇒ 重问一次矩阵", 2, l.calls("features-matrix").size)
        }

    @Test
    fun `拒了：开关回读回的样子，那一行底下那一句（拒）；同一台再拨（别的一行）那一句清掉`() =
        runTest {
            var refuse = true
            val b = open(fileLink { a -> if (refuse) Reply.Failed(Failed("refused", "后端·被用着", "d")) else wrote(a) })
            b.toggle("files", false)
            runCurrent()
            val r = b.row("files")
            assertTrue(r.on)
            assertEquals("后端·被用着", r.refused)
            assertNull(r.unsure)
            assertFalse(b.state.value.pending)
            refuse = false
            b.toggle("plan", true)
            runCurrent()
            assertNull("同一台再拨 ⇒ 拒的那一句清掉", b.row("files").refused)
        }

    @Test
    fun `写出去没等到回话（不知道）：那一行底下那一句、不算拒，开关回读回的样子，当场重问一次矩阵；再拨就清`() =
        runTest {
            var lost = true
            val l = fileLink { a -> if (lost) Reply.TimedOut("t-没等到", "t-detail") else wrote(a) }
            val b = open(l)
            b.toggle("files", false)
            runCurrent()
            val r = b.row("files")
            assertEquals("t-没等到", r.unsure)
            assertNull("不当拒", r.refused)
            assertTrue("开关在读回的样子", r.on)
            assertEquals("不知道 ⇒ 重问一次矩阵", 2, l.calls("features-matrix").size)
            assertFalse(b.state.value.pending)
            lost = false
            b.toggle("plan", true)
            runCurrent()
            assertNull("同一台再拨 ⇒ 那一句清掉", b.row("files").unsure)
            assertTrue(b.state.value.pending)
        }

    @Test
    fun `重启：没有要打断的直接重启；有就先摆那两行，取消不重启、确认才重启`() =
        runTest {
            val l = link()
            val b = open(l)
            b.restart()
            runCurrent()
            assertEquals(1, restarts.size)
            val asked = l.calls("machine-interrupts").single()
            assertEquals("restart", asked?.get("act"))
            assertNull("问的是这台自己（不带别台的名字）", asked?.get("machine"))
            val rows = listOf(mapOf("label" to "后端·中断", "items" to listOf("会话甲")))
            l.answer = { cmd, _ -> if (cmd == "machine-interrupts") Reply.Ok(mapOf("relayedSessions" to 1, "relayedMaybe" to 0, "liveStreams" to 0, "forwards" to 0, "rows" to rows)) else Reply.Ok(matrixNow) }
            b.restart()
            runCurrent()
            assertEquals(listOf("后端·中断"), b.confirmLabels())
            assertEquals(1, restarts.size)
            b.dismiss()
            assertNull(b.state.value.confirm)
            b.restart()
            runCurrent()
            b.confirmRestart()
            runCurrent()
            assertEquals(2, restarts.size)
            assertNull(b.state.value.confirm)
        }

    @Test
    fun `问不到会打断什么：框里是那一句（核心写的）；重问矩阵没成：条不露`() =
        runTest {
            val l = fileLink()
            val base = l.answer
            l.answer = { cmd, a -> if (cmd == "machine-interrupts") Reply.TimedOut("t-said", "t-detail") else base(cmd, a) }
            val b = open(l)
            b.toggle("files", false)
            runCurrent()
            assertTrue(b.state.value.pending)
            b.restart()
            runCurrent()
            assertEquals(listOf("t-said"), b.confirmLabels())
            b.dismiss()
            l.answer = { _, _ -> Reply.TimedOut("m-said", "m-detail") }
            b.reload()
            runCurrent()
            assertFalse("读不出那一列 ⇒ 说不清有没有没生效的，条不露", b.state.value.pending)
        }

    @Test
    fun `重启没成：条上那一句；成了之后接上新的一条，重问矩阵，跑着的跟 next 对上了条就消`() =
        runTest {
            val l = fileLink()
            val b = open(l)
            b.toggle("files", false)
            runCurrent()
            restartSaid = "后端·停不下"
            b.restart()
            runCurrent()
            assertEquals("后端·停不下", b.state.value.restartFailed)
            assertTrue(b.state.value.pending)
            restartSaid = null
            b.restart()
            runCurrent()
            assertNull(b.state.value.restartFailed)
            running.putAll(file)
            l.state.value = LinkLine.Up(2L, machineOf(MachineStateKind.UP))
            runCurrent()
            assertEquals("进来 · 写成 · 重接各问一次", 3, l.calls("features-matrix").size)
            assertFalse("新那一位照文件起来了 ⇒ 没有没生效的", b.state.value.pending)
        }
}
