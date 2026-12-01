package com.ccmonitor.mobile.core.claude.link

import com.ccmonitor.mobile.core.wire.gen.AgentPick
import com.ccmonitor.mobile.core.wire.gen.CommandScope
import com.ccmonitor.mobile.core.wire.gen.ModeSwitchResult
import com.ccmonitor.mobile.core.wire.gen.QueuePutOutcome
import com.ccmonitor.mobile.core.wire.gen.SessionAct
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

/** 会话中途那几问（换模型 · 切档 · 命令清单 · 说一句）：入参照协议的格，回包照 `src/shared/ccm/sessions.md` 那几形解。 */
class SessionsMidTest {
    @Test
    fun `session-model：回包带读回的显示名`() {
        val r = SessionModel.of(mapOf("result" to "done", "model" to "Opus 5.5 (1M context)", "said" to "已换成 Opus 5.5"))!!
        assertEquals(ModeSwitchResult.DONE, r.result)
        assertEquals("Opus 5.5 (1M context)", r.model)
        // 先取出结果、断言结局，再看 model：解不出（null）不许当成「没读到」混过去。
        val unread = SessionModel.of(mapOf("result" to "unsure", "model" to null))!!
        assertEquals(ModeSwitchResult.UNSURE, unread.result)
        assertNull("没读到 ⇒ null", unread.model)
    }

    @Test
    fun `换模型 · 切档算不算没成：被拒 · 结果未知算，换成了 · 已发出不算`() {
        assertEquals(
            mapOf(ModeSwitchResult.DONE to false, ModeSwitchResult.SENT to false, ModeSwitchResult.REFUSED to true, ModeSwitchResult.UNSURE to true),
            ModeSwitchResult.entries.associateWith(SessionModel::missed),
        )
    }

    @Test
    fun `session-model：选了推理档 ⇒ 入参带 effort；没选 ⇒ 不带这一格`() {
        assertEquals(mapOf("sid" to "s1", "model" to "opus", "client" to "mobile", "effort" to "high"), SessionModel.args("s1", "opus", "high"))
        assertEquals(mapOf("sid" to "s1", "model" to "sonnet", "client" to "mobile"), SessionModel.args("s1", "sonnet", null))
    }

    @Test
    fun `session-permission：入参 sid · mode · client；回包照 ModeSwitched 解`() {
        assertEquals(mapOf("sid" to "s1", "mode" to "plan", "client" to "mobile"), SessionPermission.args("s1", "plan"))
        val r = SessionPermission.of(mapOf("result" to "done", "mode" to "plan", "modeText" to "规划模式"))
        assertEquals(ModeSwitchResult.DONE, r?.result)
        assertEquals("规划模式", r?.modeText)
        assertEquals("先答完需手动", SessionPermission.of(mapOf("result" to "refused", "mode" to null, "modeText" to null, "why" to "waiting", "said" to "先答完需手动"))?.said)
        assertNull("结局认不出 ⇒ 解不出", SessionPermission.of(mapOf("result" to "maybe", "mode" to null, "modeText" to null)))
    }

    @Test
    fun `session-commands：入参只有 sid；命令 · Skill · 读不出的那几份照原样解`() {
        assertEquals(mapOf("sid" to "s1"), SessionCommandList.args("s1"))
        val r =
            SessionCommandList.of(
                mapOf(
                    "commands" to
                        listOf(
                            mapOf("name" to "clear", "text" to "清空", "scope" to "builtin", "scopeText" to "内置", "confirm" to true, "needsArgsText" to null, "confirmText" to "先确认"),
                            mapOf("name" to "deploy", "text" to null, "scope" to "project", "scopeText" to "本项目", "confirm" to false, "needsArgsText" to "带参数", "confirmText" to null),
                        ),
                    "skills" to listOf(mapOf("name" to "pdf", "text" to null, "say" to "用 pdf 这个 Skill")),
                    "skillsSlash" to true,
                    "problems" to listOf("读不出 x"),
                    "compact" to mapOf("say" to "/compact", "confirm" to false),
                    "clear" to null,
                ),
            )!!
        assertEquals(listOf(CommandScope.BUILTIN, CommandScope.PROJECT), r.commands.map { it.scope })
        assertEquals(listOf("先确认", null), r.commands.map { it.confirmText })
        assertEquals(listOf(null, "带参数"), r.commands.map { it.needsArgsText })
        assertEquals(SessionAct("/compact", false), r.compact)
        assertNull("那一家不支持清空 ⇒ 没有那一项", r.clear)
        assertEquals("用 pdf 这个 Skill", r.skills.single().say)
        assertEquals(true, r.skillsSlash)
        assertEquals(listOf("读不出 x"), r.problems)
        assertNull("scope 认不出 ⇒ 解不出", SessionCommandList.of(mapOf("commands" to listOf(mapOf("name" to "x", "text" to null, "scope" to "team", "scopeText" to "", "confirm" to false, "needsArgsText" to null, "confirmText" to null)), "skills" to emptyList<Any>(), "skillsSlash" to false, "problems" to emptyList<Any>(), "compact" to null, "clear" to null)))
    }

    @Test
    fun `session-queue-put：投进连着的那台、发自手机、带编号；回执照生成的那一形解`() {
        assertEquals(
            mapOf("machine" to "<local>", "sid" to "s1", "id" to "m1", "end" to "mobile", "text" to "/compact"),
            SessionQueuePut.args("s1", "m1", "/compact"),
        )
        val got = SessionQueuePut.of(mapOf("outcome" to "queued", "seq" to 3L, "said" to "q"))!!
        assertEquals(Triple(QueuePutOutcome.QUEUED, 3L, "q"), Triple(got.outcome, got.seq, got.said))
        assertNull("回执缺必填格 ⇒ 解不出", SessionQueuePut.of(mapOf("seq" to 3L)))
    }

    @Test
    fun `history-facts：入参只有路径；chip 上的两个显示字照抄，没有就是没有`() {
        assertEquals(mapOf("path" to "/p/s.jsonl"), HistoryFacts.args("/p/s.jsonl"))
        assertEquals("只有会话 id ⇒ 交 sid 那一形，不带分页格", mapOf("sid" to "s1"), HistoryFacts.bySid("s1"))
        val f = HistoryFacts.of(Fixtures.facts("modelText" to "Opus 4.5", "permissionModeText" to null))!!
        assertEquals("Opus 4.5", f.modelText)
        assertNull("线上是 null ⇒ 照收 null", f.permissionModeText)
        assertNotNull("金样里有那一句 ⇒ 照收", HistoryFacts.of(Fixtures.facts())!!.permissionModeText)
    }

    @Test
    fun `session-open-facts：那一家的权限档清单照原样解`() {
        val agents =
            SessionOpenFacts.of(
                mapOf(
                    "recent" to emptyList<Any>(),
                    "hosts" to listOf("tmux", "direct"),
                    "run" to "tmux",
                    "agents" to
                        listOf(
                            mapOf(
                                "kind" to "claude",
                                "text" to "Claude Code",
                                "models" to emptyList<Any>(),
                                "modelDefault" to mapOf("value" to "default", "text" to "默认"),
                                "modelNote" to "换模型也改此号以后新会话的默认",
                                "permissionModes" to listOf(mapOf("value" to "plan", "text" to "规划模式")),
                            ),
                        ),
                ),
            )
        val one = agents?.agents?.single()
        assertEquals(listOf(AgentPick("plan", "规划模式")), one?.permissionModes)
        assertEquals(AgentPick("default", "默认"), one?.modelDefault)
        assertEquals("换模型也改此号以后新会话的默认", one?.modelNote)
    }
}
