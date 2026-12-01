package com.ccmonitor.mobile.core.claude.link

import com.ccmonitor.mobile.core.wire.gen.Commands
import com.ccmonitor.mobile.core.wire.gen.Raw
import com.ccmonitor.mobile.core.wire.gen.RotEdit
import com.ccmonitor.mobile.core.wire.gen.RotEditAddValue
import com.ccmonitor.mobile.core.wire.gen.RotEditPruneValue
import com.ccmonitor.mobile.core.wire.gen.RotEditResetValue
import com.ccmonitor.mobile.core.wire.gen.RotEditSetValue
import com.ccmonitor.mobile.core.wire.gen.RotationSettingsReq
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class RotationTest {
    private fun reply(
        lineup: List<Any>,
        manual: Boolean,
    ) = mapOf(
        "now" to 1.0,
        "nowText" to "14:30",
        "title" to "s",
        "strategy" to null,
        "board" to mapOf("all" to emptyList<Any>(), "rows" to emptyList<Any>()),
        "start" to "work",
        "current" to "work",
        "lineup" to lineup,
        "manual" to manual,
        "off" to emptyList<String>(),
        "accounts" to emptyList<Any>(),
        "listed" to 0.0,
        "decision" to null,
        "log" to emptyList<Any>(),
        "hints" to emptyList<Any>(),
    )

    @Test
    fun `rotation-view：不轮换（strategy · decision 为 null、没有推演）照样解得开；缺必有的 lineup ⇒ 解不出`() {
        val none = reply(emptyList(), false)
        assertEquals("work", Rotation.ofView(none)?.start)
        assertNull(Rotation.ofView(none - "lineup"))
    }

    @Test
    fun `rotation-view 会话那一形：顺序一号一行，右格的字 · 能不能拖 · 手动排过都是那台给的`() {
        val line = mapOf("account" to "lab", "group" to "next", "state" to "下一个 · 约 16:50", "movable" to true, "why" to "余量多")
        val v = Rotation.ofView(reply(listOf(line), true))
        val got = v?.lineup?.single()
        assertEquals(listOf("下一个 · 约 16:50", "余量多"), listOf(got?.state, got?.why))
        assertEquals(listOf(true, true), listOf(got?.movable, v?.manual))
    }

    @Test
    fun `入参：会话那一形不带推几小时；设置页带 id 与推几小时；改一格带那份的版本；这台用哪份 · 会话进哪个池子不带别的`() {
        assertEquals(mapOf("target" to mapOf("sid" to "s")), Rotation.view(RotWhere.Session("s"), 12))
        assertEquals(mapOf("target" to mapOf("strategy" to "a"), "hours" to 24L), Rotation.view(RotWhere.Strategy("a"), 24))
        val add = RotEdit.Add(RotEditAddValue("x"))
        assertEquals(Commands.RotationSettings.args(RotationSettingsReq("a", add, "r")), Rotation.settings("a", add, "r"))
        assertEquals(mapOf("strategy" to "a", "edit" to mapOf("add" to mapOf("account" to "x")), "ifRev" to "r"), Rotation.settings("a", add, "r"))
        assertEquals(mapOf("strategy" to "a"), Rotation.plan("a"))
        assertEquals(mapOf("sid" to "s", "pool" to null), Rotation.join("s", null))
    }

    @Test
    fun `恢复默认带格名（号那一行再带行号）；清掉库里没有的号是空的一形`() {
        fun edit(e: RotEdit): Any? = Rotation.settings("a", e, "r")["edit"]
        assertEquals(mapOf("reset" to mapOf("key" to "close")), edit(RotEdit.Reset(RotEditResetValue("close"))))
        assertEquals(mapOf("reset" to mapOf("key" to "delay", "row" to 2L)), edit(RotEdit.Reset(RotEditResetValue("delay", 2L))))
        assertEquals(mapOf("prune" to emptyMap<String, Any?>()), edit(RotEdit.Prune(RotEditPruneValue)))
    }

    @Test
    fun `设一格：值照原样写成 Raw（声明里任意型），行号缺 ⇒ 不带`() {
        assertEquals(RotEdit.Set(RotEditSetValue("k", null, Raw("1"))), Rotation.set("k", null, 1))
        assertEquals(RotEdit.Set(RotEditSetValue("k", 0L, Raw("null"))), Rotation.set("k", 0, null))
        assertEquals(RotEdit.Set(RotEditSetValue("smart", null, Raw("false"))), Rotation.set("smart", null, false))
        assertEquals(mapOf("set" to mapOf("key" to "k", "row" to 2L, "v" to "a")), Rotation.settings("x", Rotation.set("k", 2, "a"), "r")["edit"])
        // 键值里值是 null 的格照写（与入参同一种写法），不悄悄丢掉
        assertEquals(RotEdit.Set(RotEditSetValue("k", null, Raw("""{"a":null}"""))), Rotation.set("k", null, mapOf("a" to null)))
    }

    @Test(expected = IllegalArgumentException::class)
    fun `改设置只收生成的 RotEdit`() {
        Rotation.settings("a", mapOf("prune" to emptyMap<String, Any?>()), "r")
    }
}
