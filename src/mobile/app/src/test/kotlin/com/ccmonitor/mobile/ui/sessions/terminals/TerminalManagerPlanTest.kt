package com.ccmonitor.mobile.ui.sessions.terminals

import com.ccmonitor.mobile.core.claude.link.TerminalsList
import com.ccmonitor.mobile.core.copy.copyText
import com.ccmonitor.mobile.testing.KotlinSourceScanner
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * tmux 管理窗的排法照那台的名单：带 `session.sid` 的进「会话所在的终端」，别的进「终端会话」；
 * 能不能结束照每行的 `can.end`（不能 ⇒ 不给［结束］、第二行写那台那一句），手机不自己判。
 * 起 agent 只走终端屏「用哪个启动」那一排（见最后一条）。
 */
class TerminalManagerPlanTest {
    private fun terminal(
        name: String,
        sid: String?,
        end: Any = true,
    ) = mapOf(
        "terminal" to "h-$name",
        "host" to "tmux",
        "name" to name,
        "title" to name,
        "program" to "bash",
        "cwd" to "/w",
        "session" to sid?.let { mapOf("sid" to it, "agent" to "claude") },
        "started_by" to mapOf("client" to null, "mine" to true),
        "clients" to emptyList<Any>(),
        "input" to mapOf("kind" to "shared"),
        "state" to "running",
        "last_activity" to 0,
        "can" to mapOf("input" to true, "end" to end),
    )

    private fun rows(vararg t: Map<String, Any?>) = TerminalsList.of(mapOf("terminals" to t.toList(), "complete" to true))!!

    @Test
    fun `那台说不能结束的那一行没有结束，第二行写那台那一句`() {
        val refused = mapOf("no" to "not_yours", "said" to "S-not-ours")
        val plan = terminalPlan(rows(terminal("cc", "s1"), terminal("docs", "s2", refused), terminal("scratch", null)))
        val docs = plan.flatMap { it.lines }.single { it.row.name == "docs" }
        assertFalse("can.end 说不能 ⇒ 不画［结束］", docs.endable)
        assertEquals("S-not-ours", docs.note)
        val cc = plan.flatMap { it.lines }.single { it.row.name == "cc" }
        assertTrue(cc.endable)
        assertNull(cc.note)
    }

    @Test
    fun `照 session_sid 分两组：会话所在的终端在前，终端会话在后；空的那组不画`() {
        val plan = terminalPlan(rows(terminal("scratch", null), terminal("cc", "s1"), terminal("docs", "s2")))
        assertEquals(listOf(copyText("mobTerms.group.session"), copyText("mobTerms.group.plain")), plan.map { it.head })
        assertEquals(listOf(listOf("cc", "docs"), listOf("scratch")), plan.map { g -> g.lines.map { it.row.name } })
        assertEquals(listOf(copyText("mobTerms.group.plain")), terminalPlan(rows(terminal("scratch", null))).map { it.head })
        assertTrue(terminalPlan(emptyList()).isEmpty())
    }

    /**
     * 起 agent 的入口只有终端屏「用哪个启动」那一排：`LaunchAliasRow` 恰一处调用（终端屏）、`startAlias` 只经它、
     * 敲那台写好的别名那一行（`.start`）只在 `startAlias` 里。别处再造一个入口（另一处调 `LaunchAliasRow` · 引 `startAlias` ·
     * 拿 `Profiles.Alias` 的 `.start` 往 shell 里敲）⇒ 红。注释不算。
     */
    @Test
    fun `起 agent 的入口只有用哪个启动那一排`() {
        val root = listOf(File(".."), File(".")).first { File(it, "core-claude").isDirectory && File(it, "app").isDirectory }
        val sources =
            root
                .listFiles()!!
                .map { File(it, "src/main") }
                .filter { it.isDirectory }
                .flatMap { d -> d.walkTopDown().filter { it.isFile && it.extension == "kt" }.toList() }
                .map { it.name to KotlinSourceScanner.codeOnlyKeepingLiterals(it.readText()) }
        assertTrue("前提：得扫到手机源码（实得 ${sources.size} 份）", sources.size > 20)

        fun hits(re: Regex) = sources.flatMap { (name, code) -> List(re.findAll(code).count()) { name } }.sorted()
        assertEquals("LaunchAliasRow 的调用只在终端屏一处", listOf("SessionScreen.kt"), hits(Regex("""(?<!fun )\bLaunchAliasRow\(""")))
        assertEquals(
            "startAlias 只有定义与交给 LaunchAliasRow 那一处",
            listOf("SessionScreen.kt", "SessionViewModel.kt"),
            hits(Regex("""\bstartAlias\b""")),
        )
        assertTrue("交给 LaunchAliasRow 的就是 startAlias", sources.any { (n, c) -> n == "SessionScreen.kt" && c.contains("LaunchAliasRow(aliases, vm::startAlias)") })
        assertEquals("敲别名那一行只在 startAlias", listOf("SessionViewModel.kt"), hits(Regex("""\$\{\w+\.start\}""")))
    }
}
