package com.ccmonitor.mobile.ui.sessions.record

import com.ccmonitor.mobile.core.claude.link.Reply
import com.ccmonitor.mobile.core.claude.model.RenderUnit
import com.ccmonitor.mobile.core.copy.copyText
import com.ccmonitor.mobile.core.wire.gen.AgentPick
import com.ccmonitor.mobile.core.wire.gen.Allow
import com.ccmonitor.mobile.core.wire.gen.Inl
import com.ccmonitor.mobile.core.wire.gen.MdBlock
import com.ccmonitor.mobile.ui.Faces
import com.ccmonitor.mobile.ui.Wires
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * 聊天屏输入那一圈的会话中途四样 ＋ 逐字流：
 * 换模型 · 切权限档换成了才照会话事实换字、没读回字不动 ＋ 一句；［+］面板的清单 · 动作都问那台；活卡照那台的帧长、撤。
 */
@OptIn(ExperimentalCoroutinesApi::class)
class ChatSessionMidTest {
    private val file = FakeCoreLink.File()

    private fun TestScope.existing(
        link: FakeCoreLink,
        answer: (String, Map<String, Any?>?) -> Reply?,
    ): ChatSession {
        link.report("s1", "/h/proj")
        link.answer = { cmd, args -> answer(cmd, args) ?: file.answer(cmd, args) ?: Reply.LinkDown }
        return ChatSession(link, link, ChatTarget.Existing("s1"), "box", backgroundScope).also {
            it.open()
            it.visible(true)
        }
    }

    private val opus = AgentPick("opus", "Opus")
    private val plan = AgentPick("plan", "规划模式")

    /** 会话事实那一问：字照此刻 [model] · [mode] 那几格（换成了之后再问一次就是新的）。 */
    private class Facts {
        var model: Pair<String, String>? = null
        var mode: Pair<String, String>? = null

        fun reply(): Reply =
            Reply.Ok(Wires.facts("modelText" to model?.second, "modelPick" to model?.first, "permissionMode" to mode?.first, "permissionModeText" to mode?.second))
    }

    @Test
    fun `换模型：转圈期间两颗都在换、读回 done 才再问会话事实、字照它；勾上事实那一项`() =
        runTest {
            val link = FakeCoreLink()
            val facts = Facts()
            val s =
                existing(link) { cmd, _ ->
                    when (cmd) {
                        "session-model" -> Reply.Ok(mapOf("result" to "done", "model" to "Opus 5.5 (1M context)", "said" to "已换成")).also { facts.model = "opus" to "Opus 5.5 (1M context)" }
                        "history-facts" -> facts.reply()
                        else -> null
                    }
                }
            runCurrent()
            s.switchModel(opus, null)
            assertEquals("点了当场转圈、写换成的那一项", opus, s.state.value.model.pending)
            s.switchPermission(plan)
            assertNull("正在换模型时不起切档那一趟", s.state.value.permission.pending)
            runCurrent()
            val chip = s.state.value.model
            assertNull(chip.pending)
            assertEquals("会话事实那一个字", "Opus 5.5 (1M context)", chip.text)
            assertEquals("opus", chip.value)
            assertEquals("那台带了那一句 ⇒ 照摆（读回了字也不吞）", "已换成", s.state.value.note)
            assertEquals(listOf(mapOf("sid" to "s1", "model" to "opus", "client" to "mobile")), link.calls("session-model"))
            assertTrue(link.calls("session-permission").isEmpty())
        }

    @Test
    fun `换模型带推理档：选了档 ⇒ session-model 带 effort；没档的模型 ⇒ 不带`() =
        runTest {
            val link = FakeCoreLink()
            val facts = Facts()
            val s =
                existing(link) { cmd, _ ->
                    when (cmd) {
                        "session-model" -> Reply.Ok(mapOf("result" to "done", "model" to "Opus", "said" to null)).also { facts.model = "opus" to "Opus" }
                        "history-facts" -> facts.reply()
                        else -> null
                    }
                }
            runCurrent()
            s.switchModel(AgentPick("opus", "Opus", efforts = listOf(AgentPick("low", "低"), AgentPick("high", "高")), defaultEffort = "high"), "low")
            runCurrent()
            s.switchModel(AgentPick("sonnet", "Sonnet"), null)
            runCurrent()
            assertEquals(
                listOf(mapOf("sid" to "s1", "model" to "opus", "client" to "mobile", "effort" to "low"), mapOf("sid" to "s1", "model" to "sonnet", "client" to "mobile")),
                link.calls("session-model"),
            )
        }

    @Test
    fun `换模型没读回（unsure · 超时）⇒ 字不动 ＋ 一句；那台带了那一句就照它`() =
        runTest {
            val link = FakeCoreLink()
            val facts = Facts()
            val replies = ArrayDeque(listOf<Reply>(Reply.Ok(mapOf("result" to "done", "model" to "Sonnet", "said" to null)), Reply.TimedOut("t-said", ""), Reply.Ok(mapOf("result" to "unsure", "model" to null, "said" to "结果未知，看一眼终端"))))
            val s =
                existing(link) { cmd, _ ->
                    when (cmd) {
                        // 头一趟换成了：那台记录里此刻是 Sonnet；后两趟没读回，记录不变。
                        "session-model" -> replies.removeFirst().also { if (facts.model == null) facts.model = "sonnet" to "Sonnet" }
                        "history-facts" -> facts.reply()
                        else -> null
                    }
                }
            runCurrent()
            s.switchModel(AgentPick("sonnet", "Sonnet"), null)
            runCurrent()
            assertEquals("Sonnet", s.state.value.model.text)
            s.switchModel(opus, null)
            runCurrent()
            assertEquals("超时 ⇒ 回原字", "Sonnet", s.state.value.model.text)
            assertEquals("sonnet", s.state.value.model.value)
            assertEquals(copyText("session.model.unsure"), s.state.value.note)
            s.switchModel(opus, null)
            runCurrent()
            assertEquals("Sonnet", s.state.value.model.text)
            assertEquals("结果未知，看一眼终端", s.state.value.note)
        }

    @Test
    fun `切权限档：done ⇒ 再问会话事实、字照它；那台拒（在等人）⇒ 字不动 ＋ 它那一句`() =
        runTest {
            val link = FakeCoreLink()
            val facts = Facts()
            val replies =
                ArrayDeque(
                    listOf(
                        mapOf("result" to "done", "mode" to "plan", "modeText" to "规划模式"),
                        mapOf("result" to "refused", "mode" to null, "modeText" to null, "why" to "waiting", "said" to "先答完需手动"),
                    ),
                )
            val s =
                existing(link) { cmd, _ ->
                    when (cmd) {
                        // 头一趟换成了：那台记录里此刻是规划模式。
                        "session-permission" -> Reply.Ok(replies.removeFirst()).also { if (facts.mode == null) facts.mode = "plan" to "规划模式" }
                        "history-facts" -> facts.reply()
                        else -> null
                    }
                }
            runCurrent()
            s.switchPermission(plan)
            runCurrent()
            assertEquals("规划模式", s.state.value.permission.text)
            assertEquals(listOf(mapOf("sid" to "s1", "mode" to "plan", "client" to "mobile")), link.calls("session-permission"))
            s.switchPermission(AgentPick("default", "逐个确认"))
            runCurrent()
            assertEquals("规划模式", s.state.value.permission.text)
            assertEquals("先答完需手动", s.state.value.note)
            assertEquals("plan", s.state.value.permission.value)
        }

    @Test
    fun `chip 的字：打开时照 history-facts 那台写好的两个字、模型抽屉勾 modelPick`() =
        runTest {
            val link = FakeCoreLink()
            val s =
                existing(link) { cmd, _ ->
                    when (cmd) {
                        "history-facts" -> Reply.Ok(Wires.facts("modelText" to "Opus 4.5", "modelPick" to "opus", "permissionModeText" to "自动接受编辑"))
                        else -> null
                    }
                }
            runCurrent()
            assertEquals(listOf(mapOf("path" to "/p/s1.jsonl")), link.calls("history-facts"))
            assertEquals("Opus 4.5", s.state.value.model.text)
            assertEquals("opus", s.state.value.model.value)
            assertEquals("自动接受编辑", s.state.value.permission.text)
        }

    @Test
    fun `能不能换照那台给的脸上的 can；离开活了照那一帧的脸；那台离线 ⇒ 两颗都灰、写离线那一句`() =
        runTest {
            val link = FakeCoreLink()
            val s = existing(link) { _, _ -> null }
            val idle = Faces.of("live-idle")
            link.report("s1", "/h/proj", idle.copy(can = idle.can.copy(model = Allow.No("本轮结束后可换模型"))))
            runCurrent()
            assertEquals("本轮结束后可换模型", s.state.value.model.blocked)
            assertNull(s.state.value.permission.blocked)
            link.left("s1", Faces.of("ended"))
            runCurrent()
            assertNull(s.state.value.model.blocked)
            assertNull(s.state.value.permission.blocked)
            link.state.value = linkDown("")
            runCurrent()
            val off = FakeCoreLink.OFFLINE
            assertEquals(off to off, s.state.value.model.blocked to s.state.value.permission.blocked)
        }

    @Test
    fun `被顶替（清空之后另起一份）⇒ 跟到顶替它的那一条、从新记录读`() =
        runTest {
            val link = FakeCoreLink()
            file.records += FakeCoreLink.human("u1", "旧的那句")
            val s = existing(link) { _, _ -> null }
            runCurrent()
            assertEquals(1, s.state.value.units.size)
            file.records.clear()
            link.report("s2", "/h/proj")
            link.table.value = link.table.value.copy(live = link.table.value.live - "s1", successors = mapOf("s1" to "s2"))
            runCurrent()
            assertEquals("s2", s.state.value.sid)
            assertEquals("旧记录那几条不留", 0, s.state.value.units.size)
            assertEquals("/p/s2.jsonl", link.calls("history-tail").last()?.get("path"))
            assertEquals(setOf("s2"), link.watching())
        }

    @Test
    fun `抽屉里列的是那台给这条会话那一家的模型与权限档`() =
        runTest {
            val link = FakeCoreLink()
            val facts =
                mapOf(
                    "recent" to emptyList<Any>(),
                    "hosts" to listOf("tmux", "direct"),
                    "run" to "tmux",
                    "agents" to
                        listOf(
                            mapOf(
                                "kind" to "claude",
                                "text" to "Claude Code",
                                "models" to listOf(mapOf("value" to "opus", "text" to "Opus")),
                                "modelDefault" to mapOf("value" to "default", "text" to "默认"),
                                "modelNote" to "换模型也改此号以后新会话的默认",
                                "permissionModes" to listOf(mapOf("value" to "plan", "text" to "规划模式")),
                            ),
                        ),
                )
            val s = existing(link) { cmd, _ -> if (cmd == "session-open-facts") Reply.Ok(facts) else null }
            runCurrent()
            s.loadPicks()
            runCurrent()
            assertEquals(Picks(listOf(opus), listOf(plan), AgentPick("default", "默认"), "换模型也改此号以后新会话的默认"), s.state.value.picks)
            s.loadPicks()
            runCurrent()
            assertEquals("问到过就不再问", 1, link.calls("session-open-facts").size)
        }

    @Test
    fun `［+］面板：清单问那台这条会话的；读不出 ⇒ 那一句`() =
        runTest {
            val link = FakeCoreLink()
            val list = mapOf("commands" to emptyList<Any>(), "skills" to listOf(mapOf("name" to "pdf", "text" to null, "say" to "用 pdf")), "skillsSlash" to true, "problems" to emptyList<Any>())
            var fail = false
            val s = existing(link) { cmd, _ -> if (cmd == "session-commands") (if (fail) FakeCoreLink.failed("读不出命令") else Reply.Ok(list)) else null }
            runCurrent()
            s.loadCommands()
            assertEquals(CommandsView.Loading, s.state.value.commands)
            runCurrent()
            val ready = s.state.value.commands as CommandsView.Ready
            val skill = ready.list.skills.single()
            assertEquals("用 pdf", skill.say)
            assertEquals(listOf(mapOf("sid" to "s1")), link.calls("session-commands"))
            fail = true
            s.loadCommands()
            runCurrent()
            assertEquals(CommandsView.Failed("读不出命令"), s.state.value.commands)
        }

    @Test
    fun `面板里的动作同 ➤ 那一句：进待发、投进那条会话的输入队；没回执 ⇒ 在输入框上方发送中，回执到了离开待发`() =
        runTest {
            val link = FakeCoreLink()
            val replies = ArrayDeque(listOf<Reply>(Reply.Ok(mapOf("outcome" to "queued", "seq" to 1L, "said" to "q-1")), Reply.TimedOut("t-said", "")))
            val s = existing(link) { cmd, _ -> if (cmd == "session-queue-put") replies.removeFirst() else null }
            runCurrent()
            s.say("/compact")
            runCurrent()
            s.say("/clear")
            runCurrent()
            assertNull(s.state.value.note)
            assertEquals(listOf("/compact", "/clear"), link.calls("session-queue-put").map { it?.get("text") })
            assertTrue(
                "回执到了的不另画进流",
                s.state.value.units
                    .filterIsInstance<RenderUnit.UserText>()
                    .isEmpty(),
            )
            val box = s.state.value.outbox
            assertEquals("连着、没回执 ⇒「排队 · 无应答」，不借 heldSaid", listOf("/clear" to copyText("beQueue.said.noAnswer")), box.map { it.text to it.said })
        }

    /** 核心交来的一处整份：[texts] 每一项一张卡（一块正文）。 */
    private fun cards(
        vararg texts: String,
        sid: String = "s1",
        run: String? = null,
    ) = mapOf(
        "sid" to sid,
        "cards" to
            texts.mapIndexed { i, t ->
                mapOf("card" to i.toDouble(), "rid" to "r$i", "phase" to "streaming", "clipped" to false, "head" to "核心·头", "body" to listOf(mapOf("t" to "p", "k" to listOf(t))))
            },
    ) + (run?.let { mapOf("run" to it) } ?: emptyMap())

    @Test
    fun `逐字流：这条会话主运行那一处的整份照画；别的会话 · 子运行的不画；那一处空了就撤`() =
        runTest {
            val link = FakeCoreLink()
            val s = existing(link) { _, _ -> null }
            runCurrent()
            link.live(cards("改"))
            link.live(cards("别的会话", sid = "s2"))
            link.live(cards("子运行", run = "a1"))
            link.live(cards("改好了"))
            runCurrent()
            val texts =
                s.state.value.live
                    .map { it.body.single() }
            assertEquals(listOf(MdBlock.P(listOf(Inl.Text("改好了")))), texts)
            link.live(cards())
            runCurrent()
            assertEquals(emptyList<Any>(), s.state.value.live)
        }
}
