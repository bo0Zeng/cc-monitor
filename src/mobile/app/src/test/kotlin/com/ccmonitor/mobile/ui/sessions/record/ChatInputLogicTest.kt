package com.ccmonitor.mobile.ui.sessions.record

import com.ccmonitor.mobile.core.copy.copyText
import com.ccmonitor.mobile.core.wire.gen.AgentPick
import com.ccmonitor.mobile.core.wire.gen.CommandScope
import com.ccmonitor.mobile.core.wire.gen.ComposeHint
import com.ccmonitor.mobile.core.wire.gen.SessionAct
import com.ccmonitor.mobile.core.wire.gen.SessionCommand
import com.ccmonitor.mobile.core.wire.gen.SessionCommands
import com.ccmonitor.mobile.core.wire.gen.ShellMode
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** 输入那一圈的几处纯判定：chip 写什么 · ［+］面板下面两行在不在 · 点命令填进去的字 · 分组。 */
class ChatInputLogicTest {
    private fun cmd(
        name: String,
        scope: CommandScope = CommandScope.BUILTIN,
        scopeText: String = "内置",
        needsArgs: String? = null,
        confirm: String? = null,
    ) = SessionCommand(name, null, scope, scopeText, confirm = confirm != null, needsArgsText = needsArgs, confirmText = confirm)

    @Test
    fun `chip：正在换写换成的那一项；读回过写读回的字；都没有写这颗是什么`() {
        assertEquals("模型", chipText(SwitchChip(), "模型"))
        assertEquals("Opus 5.5", chipText(SwitchChip(text = "Opus 5.5"), "模型"))
        assertEquals("Sonnet", chipText(SwitchChip(text = "Opus 5.5", pending = AgentPick("sonnet", "Sonnet")), "模型"))
    }

    @Test
    fun `推理档：模型有 efforts ⇒ 点了升起选档那一屏，各档照那台的先后与字、勾 defaultEffort；没有 ⇒ 不出那一屏`() {
        val efforts = listOf(AgentPick("medium", "中"), AgentPick("high", "高"), AgentPick("low", "低"))
        val opus = AgentPick("opus", "Opus", efforts = efforts, defaultEffort = "high")
        assertEquals(InputSheet.Efforts(opus), afterModelPick(opus))
        assertEquals(listOf(efforts[0] to false, efforts[1] to true, efforts[2] to false), effortRows(opus))
        assertNull("没档 ⇒ 当场换", afterModelPick(AgentPick("sonnet", "Sonnet")))
        assertNull("档是空的 ⇒ 当场换", afterModelPick(AgentPick("sonnet", "Sonnet", efforts = emptyList())))
        assertEquals("没说缺省 ⇒ 一档都不勾", listOf(efforts[0] to false, efforts[1] to false, efforts[2] to false), effortRows(opus.copy(defaultEffort = null)))
    }

    @Test
    fun `面板下面两行：那份清单给了哪一个画哪一个，说的那一句与先不先确认照它；命令行尾照那台写好的标`() {
        val compact = SessionAct("/compact", false)
        val clear = SessionAct("/clear", true)
        assertEquals(listOf(copyText("mobPlus.row.compact") to compact, copyText("mobPlus.row.clear") to clear), oneShots(SessionCommands(emptyList(), emptyList(), false, emptyList(), compact, clear)))
        assertEquals("那一家不给 ⇒ 不画，同名命令在清单里也不算", emptyList<Pair<String, SessionAct>>(), oneShots(SessionCommands(listOf(cmd("compact"), cmd("clear")), emptyList(), false, emptyList(), null, null)))
        assertEquals(listOf("带参数", "先确认"), commandMarks(cmd("x", needsArgs = "带参数", confirm = "先确认")))
        assertEquals(emptyList<String>(), commandMarks(cmd("y")))
    }

    @Test
    fun `chip 上方那一行：没成的那一句（琥珀）先于不能换的那一句（灰）；同一个原因只写一遍`() {
        assertNull(chipLine(ChatUiState()))
        val waiting = ChatUiState(model = SwitchChip(blocked = "先答完需手动"), permission = SwitchChip(blocked = "先答完需手动"))
        assertEquals("先答完需手动" to false, chipLine(waiting))
        assertEquals("本轮结束后可换模型" to false, chipLine(ChatUiState(model = SwitchChip(blocked = "本轮结束后可换模型"))))
        assertEquals("只有权限档不能换也写", "x" to false, chipLine(ChatUiState(permission = SwitchChip(blocked = "x"))))
        assertEquals("换模型结果未知" to true, chipLine(waiting.copy(note = "换模型结果未知")))
    }

    @Test
    fun `点命令填进去的是 斜杠名 加一个空格；分组照那台写的住哪、组序照清单`() {
        assertEquals("/deploy ", commandDraft(cmd("deploy")))
        val groups = groupsOf(listOf(cmd("a"), cmd("d", CommandScope.PROJECT, "本项目"), cmd("b")))
        assertEquals(listOf("内置" to listOf("a", "b"), "本项目" to listOf("d")), groups.map { (h, rows) -> h to rows.map { it.name } })
    }

    private val shell = ShellMode(prefix = "!", mark = "标·夹具", hint = "占位·夹具")

    /** 假的那台：字以 `!` 开头 ⇒ 回 `shell`，别的收起；记下每一问（字 · 光标 · fresh）。 */
    private fun shellHints(asked: MutableList<Triple<String, Int, Boolean>> = mutableListOf()) =
        ComposeHints { text, cursor, fresh ->
            asked += Triple(text, cursor, fresh)
            HintGot.Ok(ComposeHint(open = false, rows = emptyList(), said = null, shell = shell.takeIf { text.startsWith("!") }))
        }

    @Test
    fun `shell 模式：回包带 shell ⇒ 进模式、框里拿掉前缀；模式里问的字带前缀、不带 fresh；框空时退格出模式`() =
        runTest {
            val asked = mutableListOf<Triple<String, Int, Boolean>>()
            val h = shellHints(asked)
            assertNull("新的一份不在模式里", h.shell)
            assertEquals("框里换成拿掉前缀的字", "ls", h.update("!ls", 3))
            assertEquals(shell, h.shell)
            assertNull("模式里框里的字不动", h.update("/usr/bin/x", 10))
            assertEquals(Triple("!/usr/bin/x", 11, false), asked.last())
            assertFalse("框里有字的退格归框", h.backspace("x"))
            assertEquals(shell, h.shell)
            assertTrue("框空时退格出模式", h.backspace(""))
            assertNull(h.shell)
            assertNull("出了模式、不以前缀开头 ⇒ 不进", h.update("abc", 3))
            assertNull(h.shell)
        }

    @Test
    fun `shell 模式：交出去的是 !ls、不带附件，交后出模式；翻看前出模式`() =
        runTest {
            val h = shellHints()
            assertEquals("ls", h.update("!ls", 3))
            assertEquals("模式里交出去的那一句带前缀、不带附件", HandOff.Say("!ls"), h.handOff("ls"))
            assertNull("交后出模式", h.shell)
            assertEquals("不在模式里照常发（带附件）", HandOff.Send("hi"), h.handOff("hi"))
            h.update("!", 1)
            assertEquals(shell, h.shell)
            h.leave()
            assertNull("翻看前出模式", h.shell)
        }

    @Test
    fun `shell 模式：模式里框空 ➤ 灰着、不换成 ■；有字能发；说不了照旧空`() {
        assertEquals(Sendable.WAITING, sendableIn(shell, true, "", null))
        assertEquals(Sendable.READY, sendableIn(shell, true, "ls", null))
        assertEquals(Sendable.EMPTY, sendableIn(null, true, "", null))
        assertEquals(Sendable.EMPTY, sendableIn(shell, false, "ls", null))
    }
}
