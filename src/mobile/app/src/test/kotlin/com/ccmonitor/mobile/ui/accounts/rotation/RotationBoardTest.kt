package com.ccmonitor.mobile.ui.accounts.rotation

import com.ccmonitor.mobile.core.claude.link.Reply
import com.ccmonitor.mobile.core.claude.link.Rotation
import com.ccmonitor.mobile.core.copy.copyText
import com.ccmonitor.mobile.core.wire.gen.Changed
import com.ccmonitor.mobile.core.wire.gen.RotEdit
import com.ccmonitor.mobile.core.wire.gen.RotEditAddValue
import com.ccmonitor.mobile.core.wire.gen.RotEditMoveValue
import com.ccmonitor.mobile.core.wire.gen.RotEditPruneValue
import com.ccmonitor.mobile.core.wire.gen.RotEditRemoveValue
import com.ccmonitor.mobile.core.wire.gen.RotEditResetValue
import com.ccmonitor.mobile.core.wire.gen.RotEditSameValue
import com.ccmonitor.mobile.core.wire.gen.RotEditSegValue
import com.ccmonitor.mobile.core.wire.gen.RotFrom
import com.ccmonitor.mobile.core.wire.gen.RotHint
import com.ccmonitor.mobile.core.wire.gen.RotHintDo
import com.ccmonitor.mobile.core.wire.gen.RotSeg
import com.ccmonitor.mobile.ui.sessions.record.FakeCoreLink
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * 轮换屏的接线（桌面 `rot-mount.ts` 同一套）：每一格读的是那台回包的哪一格（手机不算）· 会话侧的临时动作 · 设置页改一格交哪条命令、
 * `ifRev` 照那份的版本带 · 各种情形的那一句来自那台。
 */
@OptIn(ExperimentalCoroutinesApi::class)
class RotationBoardTest {
    private fun cellOf(
        view: Map<String, Any?>,
        row: Int,
        key: String,
        window: String,
    ) = Rotation
        .ofView(view)!!
        .board.rows[row]
        .cells
        .first { it.key == key && it.window == window }

    /** 读一处的 `rotation-view`（会话 · 一份策略）；设置页每趟另读的池子那一形不算在里面（单测那一条）。 */
    private fun views(link: FakeCoreLink) = link.calls(Rotation.VIEW).filter { !(it?.get("target") as Map<*, *>).containsKey("pool") }

    /** 设置页读的是哪一份（`rotation-view` 入参的 `target.strategy`）。 */
    private fun shownIn(args: Map<String, Any?>?): String? = (args?.get("target") as Map<*, *>)["strategy"] as? String

    private fun TestScope.board(
        sid: String? = "s1",
        view: (Map<String, Any?>?) -> Map<String, Any?> = { RotFixture.view() },
        strategies: () -> Map<String, Any?> = { RotFixture.strategies() },
        more: (String, Map<String, Any?>?) -> Reply? = { _, _ -> null },
        changes: MutableSharedFlow<Changed>? = null,
    ): Pair<FakeCoreLink, RotationBoard> {
        val link = FakeCoreLink()
        link.answer = { cmd, args ->
            more(cmd, args) ?: when (cmd) {
                Rotation.STRATEGIES -> Reply.Ok(strategies())
                Rotation.VIEW -> Reply.Ok(view(args))
                else -> Reply.Ok(emptyMap<String, Any?>())
            }
        }
        val b = RotationBoard(link, sid, "devbox", TestScope(UnconfinedTestDispatcher(testScheduler)), changes)
        return link to b
    }

    @Test
    fun `会话：读 rotation-view {sid}（不带推几小时）；号牌照每个号身上那一枚（不另问账号清单）；画的全是回包里的那一份`() =
        runTest {
            val (link, b) = board()
            val s = b.state.value
            assertEquals(mapOf("target" to mapOf("sid" to "s1")), views(link).single())
            assertEquals("spread", s.view?.strategy?.id)
            assertEquals(
                listOf("work", "team", "lab"),
                s.view!!
                    .accounts
                    .take(s.view.listed.toInt())
                    .map { it.account },
            )
            assertEquals("team", s.view.current)
            assertEquals("Work", b.label("work"))
            assertEquals("lab", b.label("lab"))
            assertEquals("视图里没有的号照原名", "nope", b.label("nope"))
            assertEquals("wo", s.plate("work")?.text)
            assertTrue("不另问账号清单", link.calls("accounts-list").isEmpty())
            assertEquals(listOf("spread", "night"), s.list?.strategies?.map { it.id })
        }

    @Test
    fun `号牌上的小计量照那台给的 meters：有几窗几条、窗名是那台写的（只有 30 天窗的号一条）`() {
        val v = Rotation.ofView(RotFixture.view() + mapOf("accounts" to listOf(RotFixture.month("lab", 42.0), RotFixture.fact("work", 10.0, 20.0))))!!
        assertEquals(listOf("30d"), v.accounts[0].meters.map { it.key })
        assertEquals("夹具·30d", v.accounts[0].meters[0].label)
        assertEquals(listOf("30d"), v.accounts[0].windows.map { it.key })
        assertEquals(listOf("5h", "7d"), v.accounts[1].meters.map { it.key })
    }

    @Test
    fun `设置页：看本机用的那份 {strategy}；改一格交 {strategy, 意图, ifRev ＝ 那份的 rev}，那台当场存成新版、再读；「本机用」选一份 ⇒ rotation-plan`() =
        runTest {
            val (link, b) =
                board(
                    sid = null,
                    strategies = { RotFixture.strategies(plan = "night") },
                    view = { RotFixture.view(strategy = "night") },
                )
            assertEquals(mapOf("target" to mapOf("strategy" to "night"), "hours" to 12L), views(link).single())
            b.edit(Rotation.set("smart", null, false))
            assertEquals(mapOf("strategy" to "night", "edit" to mapOf("set" to mapOf("key" to "smart", "v" to false)), "ifRev" to "h:night"), link.calls(Rotation.SETTINGS).single())
            assertEquals("再读不带别的", mapOf("target" to mapOf("strategy" to "night"), "hours" to 12L), views(link).last())
            b.plan("spread")
            assertEquals(mapOf("strategy" to "spread"), link.calls(Rotation.PLAN).single())
            assertTrue(link.calls(Rotation.JOIN).isEmpty())
        }

    @Test
    fun `策略改过了：［载入新版］⇒ rotation-plan 同一份（会话 · 设置页同一条）`() =
        runTest {
            val (link, b) = board()
            b.loadNew()
            assertEquals(mapOf("strategy" to "spread"), link.calls(Rotation.PLAN).single())
            val (page, p) = board(sid = null, strategies = { RotFixture.strategies(plan = "night") }, view = { RotFixture.view(strategy = "night") })
            p.loadNew()
            assertEquals(mapOf("strategy" to "night"), page.calls(Rotation.PLAN).single())
        }

    @Test
    fun `会话的顺序照那台排好的 lineup；勾去掉 ⇒ rotation-temp off；「轮换」那一格 ⇒ rotation-join；会话侧不选策略`() =
        runTest {
            val (link, b) = board(view = { RotFixture.view(off = listOf("api")) })
            val v = b.state.value.view!!
            assertEquals(listOf("team", "work", "api", "lab"), v.lineup.map { it.account })
            assertEquals(listOf("api"), v.off)
            assertEquals(
                "夹具·work 的理由",
                v.decision!!
                    .why
                    .single()
                    .why,
            )
            assertEquals(listOf("夹具·work 的规则"), v.board.rows[0].rules)
            b.off("lab", true)
            assertEquals(mapOf("sid" to "s1", "op" to mapOf("off" to mapOf("account" to "lab", "off" to true))), link.calls(Rotation.TEMP).single())
            b.pick("night")
            assertTrue("会话侧不选策略", link.calls(Rotation.PLAN).isEmpty())
            b.join(null)
            assertEquals(mapOf("sid" to "s1", "pool" to null), link.calls(Rotation.JOIN).single())
            assertNull(b.state.value.ask)
        }

    @Test
    fun `改格没成 ⇒ 那一格底下一句「改动保存失败 · 那台的话」；stale ⇒ 不报、再读`() =
        runTest {
            var code = "refused"
            val (link, b) = board(sid = null, more = { cmd, _ -> if (cmd == Rotation.SETTINGS) RotFixture.failed(code, "延迟应在 0–300 分钟之间") else null })
            b.edit(Rotation.set("wait", 1, 1), "wait@1")
            val f = b.state.value.cellFailed!!
            assertEquals("wait@1", f.cell)
            assertEquals(copyText("rot.fail.settings") + copyText("kit.text.sep") + "延迟应在 0–300 分钟之间", f.text)
            code = "stale"
            val before = views(link).size
            b.edit(Rotation.set("smart", null, true), "smart@all")
            assertEquals(before + 1, views(link).size)
            assertNull(b.state.value.failure)
        }

    @Test
    fun `照策略排 ⇒ rotation-temp clear；顺序一号一行照回包（右格的字 · 能不能拖都是那台给的）`() =
        runTest {
            val (link, b) = board()
            b.clearTemp()
            assertEquals(mapOf("sid" to "s1", "op" to "clear"), link.calls(Rotation.TEMP).single())
            val view = b.state.value.view!!
            val line = view.lineup
            assertEquals(listOf("team", "work", "api", "lab"), line.map { it.account })
            assertEquals(listOf(false, true, true, false), line.map { it.movable })
            assertEquals("夹具·下一个 · 约 16:07", line[1].state)
        }

    @Test
    fun `立即用：rotation-use-now；那台回 unusable ⇒ 按钮下摆那台写好的整句`() =
        runTest {
            val (link, b) = board(more = { cmd, _ -> if (cmd == Rotation.USE_NOW) RotFixture.failed("unusable", "用不了") else null })
            b.useNow("lab")
            assertEquals(mapOf("sid" to "s1", "account" to "lab"), link.calls(Rotation.USE_NOW).single())
            assertEquals("lab" to "用不了", b.state.value.refused)
        }

    @Test
    fun `号牌拖动 · 移出 · 加号 · 改一段：各交一个意图（怎么排 · 照谁改 · 写成谁的是那台的）`() =
        runTest {
            val (link, b) = board(sid = null)
            b.edit(RotEdit.Move(RotEditMoveValue(2L, 0L)))
            b.edit(RotEdit.Remove(RotEditRemoveValue(1L)))
            b.edit(RotEdit.Add(RotEditAddValue("api")))
            b.edit(RotEdit.Same(RotEditSameValue("caps", 0L, "7d", false)))
            assertEquals(
                listOf(
                    mapOf("move" to mapOf("from" to 2L, "to" to 0L)),
                    mapOf("remove" to mapOf("row" to 1L)),
                    mapOf("add" to mapOf("account" to "api")),
                    mapOf("same" to mapOf("key" to "caps", "row" to 0L, "window" to "7d", "same" to false)),
                ),
                link.calls(Rotation.SETTINGS).map { it!!["edit"] },
            )
        }

    @Test
    fun `一段一行：改第几段就带第几段；新加的那一行不带；钟点交原样的字（认不认得是那台的）；有一格空着或上限不是数 ⇒ 不交`() {
        val cap = cellOf(RotFixture.view(), 1, "caps", "5h")
        assertEquals(
            RotEdit.Seg(RotEditSegValue("caps", 1L, "5h", 1L, RotSeg("20:00", "2300", 0.0))),
            segEdit(cap, 1, 1, "20:00", " 2300 ", "0"),
        )
        assertEquals(
            RotEdit.Seg(RotEditSegValue("caps", 1L, "5h", null, RotSeg("0", "24:00", 50.0))),
            segEdit(cap, 1, null, "0", "24:00", "50"),
        )
        assertNull(segEdit(cap, 1, 0, " ", "23:00", "0"))
        assertNull(segEdit(cap, 1, 0, "20:00", "23:00", ""))
        assertNull(segEdit(cap, 1, 0, "20:00", "23:00", "x"))
        val shown = cap.segs.orEmpty().map { it.fromText to it.toText }
        assertEquals("两格钟点照那台写好的字", listOf("00:00" to "24:00"), shown)
    }

    @Test
    fun `行号照那一行带的（不照第几张号牌）：号列表第 1 行这台没出 ⇒ lab 是第二张号牌、第 2 行；拖它到第一张交第 2 行挪到第 0 行`() {
        val base = RotFixture.view()
        val rows = (RotFixture.BOARD["rows"] as List<*>).map { it as Map<*, *> }
        val v =
            Rotation.ofView(
                base +
                    mapOf(
                        "board" to mapOf("all" to RotFixture.BOARD["all"], "rows" to listOf(rows[0], rows[2] + ("row" to 2.0))),
                        "accounts" to (base["accounts"] as List<*>).filter { (it as Map<*, *>)["account"] != "team" },
                        "listed" to 2.0,
                    ),
            )!!
        val listed = v.accounts.take(v.listed.toInt())
        assertEquals(listOf("work", "lab"), listed.map { it.account })
        assertEquals(2L, rowOf(v, "lab")?.row)
        assertEquals(RotEdit.Move(RotEditMoveValue(2L, 0L)), cardMove(v, listed, 1, 0))
        assertNull("松在自己身上不交", cardMove(v, listed, 1, 1))
    }

    @Test
    fun `恢复默认：后端标了 reset 的那一格才有（号那一行带行号）；清掉库里没有的号：号列表里有那台标了 missing 的号才有`() {
        val v = Rotation.ofView(RotFixture.view())!!
        val smart = v.board.all.first { it.key == "smart" }
        assertNull("没标 reset 的（哪怕自己设的）不出", resetEdit(smart, null))
        assertEquals(RotEdit.Reset(RotEditResetValue("smart")), resetEdit(smart.copy(reset = true), null))
        val caps5 = cellOf(RotFixture.view(), 1, "caps", "5h")
        assertEquals(RotEdit.Reset(RotEditResetValue("caps", 1L)), resetEdit(caps5.copy(reset = true), 1))
        assertNull(resetEdit(caps5, 1))
        assertNull("都在库里 ⇒ 没有", pruneEdit(v))
        val rows = (RotFixture.BOARD["rows"] as List<*>).map { it as Map<*, *> }
        val gone =
            Rotation.ofView(
                RotFixture.view() + ("board" to mapOf("all" to RotFixture.BOARD["all"], "rows" to listOf(rows[0], rows[1] + ("missing" to true), rows[2]))),
            )!!
        assertEquals(RotEdit.Prune(RotEditPruneValue), pruneEdit(gone))
    }

    @Test
    fun `编辑小窗照那台给的格画：显示条件不满足的格不在（挂着的缩进）· 7 天同第一窗只出那颗钮 · 号名旁的记号`() {
        val v = Rotation.ofView(RotFixture.view())!!
        val keys = { i: Int -> paneCells(v.board.rows[i]).map { (c, indent) -> c.key + (if (indent) ">" else "") } }
        assertEquals("默认切入 · 默认切出：没有挂着的格", listOf("caps", "caps", "in", "out"), keys(0))
        assertEquals("延迟切入：延迟挂在切入下", listOf("caps", "caps", "in", "wait>", "out"), keys(1))
        assertEquals("强制切出：切出条件挂在切出下", listOf("caps", "caps", "in", "out", "outTotal>"), keys(2))
        val w7 = cellOf(RotFixture.view(), 0, "caps", "7d")
        assertEquals("夹具·同 5h", w7.same)
        assertTrue("同第一窗 ⇒ 不画段", !segsShown(w7))
        assertTrue(segsShown(cellOf(RotFixture.view(), 0, "caps", "5h")))
        assertEquals(
            "夹具·合计达到",
            v.board.rows[2]
                .cells
                .first { it.key == "outTotal" }
                .lead,
        )
        assertEquals(emptyList<String>(), marksOf(v, "work").map { it.tip })
        assertEquals(listOf("↺", "⇥"), marksOf(v, "lab").map { it.glyph })
        assertEquals(listOf(true), marksOf(v, "team").map { it.dashed })
        assertEquals("号列表外的号没有记号", emptyList<Any>(), marksOf(v, "api"))
    }

    @Test
    fun `顺序那一块能做的几样只照那台的 can：都不能 ⇒ 不出拖动那句（strategy 在不在不看）；能拖 ⇒ 出；手动排过 ⇒ 那一句`() {
        val none = mapOf("reorder" to false, "off" to false)
        val all = mapOf("reorder" to true, "off" to true)
        val locked = Rotation.ofView(RotFixture.view() + ("can" to none))!!
        assertNull("有策略、那台说不能拖 ⇒ 不说拖动", orderNote(locked))
        assertEquals(false, locked.can?.off)
        assertEquals(copyText("rot.h.orderHint"), orderNote(Rotation.ofView(RotFixture.view(strategy = null) + ("can" to all))!!))
        assertEquals(copyText("rot.order.manual"), orderNote(Rotation.ofView(RotFixture.view(temp = listOf("api")) + ("can" to all) + ("manual" to true))!!))
    }

    @Test
    fun `编辑小窗底行照那台写好的整句摆；有会话还在用旧版 ⇒ 带［都载入新版］`() {
        val older = mapOf("hint" to mapOf("k" to "older", "n" to 2.0), "tone" to "plain", "text" to "夹具·2 个会话还在用旧版")
        val v = Rotation.ofView(RotFixture.view(hints = listOf(older)) + ("foot" to "夹具·底行 · 2 个会话还在用旧版"))!!
        assertEquals("夹具·底行 · 2 个会话还在用旧版" to true, paneFoot(v))
        val idle = Rotation.ofView(RotFixture.view(strategy = "night") + ("foot" to "夹具·底行 · 无会话在用"))!!
        assertEquals("夹具·底行 · 无会话在用" to false, paneFoot(idle))
    }

    @Test
    fun `放下 ⇒ 交一次 rotation-temp move {account, to}，回包才定：成 ⇒ 重读；拖到第一格那台回 unusable ⇒ 滑回、摆那台写好的整句`() =
        runTest {
            val (link, b) = board(more = { cmd, args -> if (cmd == Rotation.TEMP && ((args?.get("op") as? Map<*, *>)?.get("move") as? Map<*, *>)?.get("to") == 0.0) RotFixture.failed("unusable", "用不了") else null })
            val ends = mutableListOf<MoveEnd>()
            val reads = views(link).size
            b.drop("api", 1) { ends += it }
            assertEquals(mapOf("sid" to "s1", "op" to mapOf("move" to mapOf("account" to "api", "to" to 1.0))), link.calls(Rotation.TEMP).single())
            assertEquals("成了重读一次", reads + 1, views(link).size)
            b.drop("work", 0) { ends += it }
            assertEquals(mapOf("sid" to "s1", "op" to mapOf("move" to mapOf("account" to "work", "to" to 0.0))), link.calls(Rotation.TEMP).last())
            assertEquals(listOf(MoveEnd.DONE, MoveEnd.BACK), ends)
            assertEquals(0, link.calls(Rotation.USE_NOW).size)
            assertEquals("work" to "用不了", b.state.value.refused)
        }

    @Test
    fun `设置页的下拉 ＝ 看哪一份：选一份只换看的那份（不改这台用哪份）；这台用哪份只经「本机用」`() =
        runTest {
            val (link, b) = board(sid = null, view = { args -> RotFixture.view(strategy = shownIn(args)) })
            b.pick("night")
            assertEquals(mapOf("target" to mapOf("strategy" to "night"), "hours" to 12L), views(link).last())
            assertTrue(link.calls(Rotation.PLAN).isEmpty())
            b.edit(Rotation.set("smart", null, false))
            assertEquals("改的是看的那份", "night", link.calls(Rotation.SETTINGS).single()!!["strategy"])
            b.pick(null)
            assertTrue("看的下拉不改这台用哪份", link.calls(Rotation.PLAN).isEmpty())
            b.plan(null)
            assertEquals(mapOf("strategy" to null), link.calls(Rotation.PLAN).single())
        }

    @Test
    fun `新建策略：只问名字 ⇒ rotation-strategy-add 不带原文；设置页接着看新建的那份`() =
        runTest {
            val (link, b) =
                board(
                    sid = null,
                    strategies = { RotFixture.strategies(extra = listOf("夜里")) },
                    more = { cmd, _ -> if (cmd == Rotation.ADD) Reply.Ok(mapOf("id" to "夜里")) else null },
                )
            b.create()
            val ask = b.state.value.ask as RotAsk.Name
            assertEquals(copyText("rot.ask.createTitle"), ask.title)
            assertEquals(copyText("rot.ask.createNote"), ask.note)
            assertEquals(copyText("mobTerms.new.detached"), ask.action)
            b.named("夜里")
            assertEquals(mapOf("name" to "夜里"), link.calls(Rotation.ADD).single())
            assertEquals(mapOf("target" to mapOf("strategy" to "夜里"), "hours" to 12L), views(link).last())
        }

    @Test
    fun `设置页每趟另读池子那一形（不写家：pool 为 null）；池子卡与那几条提示照它；会话那一形不读`() =
        runTest {
            val pool = RotFixture.view(strategy = "night") + ("title" to "夹具·Claude · 2 条会话")
            val (link, b) = board(sid = null, view = { args -> if ((args?.get("target") as Map<*, *>).containsKey("pool")) pool else RotFixture.view(strategy = "night") })
            val pools = link.calls(Rotation.VIEW).filter { (it?.get("target") as Map<*, *>).containsKey("pool") }
            assertEquals(listOf(mapOf("target" to mapOf("pool" to null))), pools)
            val got = b.state.value.pool
            assertEquals("夹具·Claude · 2 条会话", got?.title)
            val (session, s) = board()
            assertTrue(session.calls(Rotation.VIEW).none { (it?.get("target") as Map<*, *>).containsKey("pool") })
            assertNull(s.state.value.pool)
        }

    @Test
    fun `格照那台解好的画：每格的值 · 从哪来 · 字；分段每窗一格、段带字`() =
        runTest {
            val (_, b) = board()
            val v = b.state.value.view!!
            val rows = v.board.rows
            val team = rows[1]
            assertEquals("夹具·team 那一行", team.line)
            val wait = team.cells.first { it.key == "wait" }
            assertEquals(RotFrom.OWN to 30.0, wait.from to wait.num)
            assertEquals("in", wait.under)
            val cap = rows[0].cells.first { it.window == "5h" }
            assertEquals("caps.5h@0", cellId(cap, 0))
            assertEquals(listOf("夹具·90.0"), cap.segs!!.map { it.text })
            assertEquals(RotFrom.SAME, rows[0].cells.first { it.window == "7d" }.from)
            assertEquals("夹具·一有额度", rows[2].cells.first { it.key == "outTotal" }.nullable)
            assertEquals(
                "夹具·智能切换的说明",
                v.board.all
                    .single()
                    .help,
            )
        }

    @Test
    fun `设时区 ⇒ rotation-strategy-tz {id, tz ＝ 提示里那台给的 zone, ifRev ＝ 策略的 rev}`() =
        runTest {
            val (link, b) = board(view = { RotFixture.view(hints = listOf(RotFixture.TZ)) })
            val n =
                b.state.value.view!!
                    .hints
                    .single()
            val tz = n.hint as RotHint.TzUnknown
            b.setTz(tz.zone)
            assertEquals(mapOf("id" to "spread", "tz" to "America/Los_Angeles", "ifRev" to "h:spread"), link.calls(Rotation.TZ).single())
        }

    @Test
    fun `照编辑器重写 ⇒ rotation-strategy-rewrite {id, ifRev ＝ 策略的 rev}；那台给齐的按钮表照原样解出`() =
        runTest {
            val (link, b) = board(view = { RotFixture.view(hints = listOf(RotFixture.OLD_CTX)) })
            val n =
                b.state.value.view!!
                    .hints
                    .single()
            assertEquals(listOf(RotHintDo.Rewrite, RotHintDo.Code("/h/strategies/spread.rhai")), n.acts!!.map { it.does })
            assertEquals(listOf("夹具·重写", "夹具·看代码"), n.acts!!.map { it.label })
            b.rewrite(n.acts!!.first().label)
            assertEquals(mapOf("id" to "spread", "ifRev" to "h:spread"), link.calls(Rotation.REWRITE).single())
        }

    @Test
    fun `提示的字是那台写好的（停发那一句连还有多久也写好）；颜色照那台给的语气`() =
        runTest {
            val (_, b) = board(view = { RotFixture.view(hints = listOf(RotFixture.HOLD, RotFixture.ERROR, RotFixture.TZ)) })
            val (hold, err, tz) =
                b.state.value.view!!
                    .hints
            assertEquals("已停发 · 18:30 team 恢复（还有 4 小时）", hold.text)
            assertEquals("策略「spread」出错：第 12 行，除数为 0", err.text)
            assertEquals("原话", err.detail)
            assertEquals(RotHintDo.Code("/h/strategies/spread.rhai"), err.acts!!.single().does)
            assertEquals(NoteTone.ERROR, toneOf(err.tone))
            assertEquals(NoteTone.WARN, toneOf(hold.tone))
            assertEquals(NoteTone.WARN, toneOf(tz.tone))
        }

    @Test
    fun `号与时间轴上的字照回包：号那一行 · 每段写的字`() =
        runTest {
            val (_, b) = board()
            val v = b.state.value.view!!
            assertEquals("夹具·work 那一行", v.board.rows[0].line)
            assertEquals("5 小时用量已到上限", v.accounts[2].blocked?.text)
            val segs =
                v.timeline!!
                    .lanes
                    .single()
                    .segs
            assertEquals(listOf("夹具·剩 42", "夹具·↻18:30"), segs.map { it.text })
            assertEquals(listOf("lab"), v.timeline!!.uses[1].skipped)
        }

    @Test
    fun `无法读取 ⇒ 红条写那台的 message，旧画面留着；重试读成了红条收起`() =
        runTest {
            var broken = false
            val (_, b) = board(more = { cmd, _ -> if (cmd == Rotation.VIEW && broken) RotFixture.failed("refused", "轮换记录无法读取 · 第 3 行格式不对") else null })
            broken = true
            b.refresh()
            assertEquals(
                "轮换记录无法读取 · 第 3 行格式不对",
                b.state.value.readFailed
                    ?.text,
            )
            assertEquals(
                "spread",
                b.state.value.view
                    ?.strategy
                    ?.id,
            )
            broken = false
            b.refresh()
            assertNull(b.state.value.readFailed)
        }

    @Test
    fun `流上 changed：这个会话的轮换 · 策略目录 ⇒ 再读；别的会话的不读`() =
        runTest {
            val changes = MutableSharedFlow<Changed>(extraBufferCapacity = 8)
            val (link, _) = board(changes = changes)
            val n = views(link).size
            changes.emit(Changed.Rotation("s2"))
            changes.emit(Changed.Quota())
            assertEquals(n, views(link).size)
            changes.emit(Changed.Rotation("s1"))
            changes.emit(Changed.RotationStrategies())
            assertEquals(n + 2, views(link).size)
        }

    @Test
    fun `策略操作：复制 · 改名（ifRev 照那份的 rev）· 删除先问 · 从文件添加`() =
        runTest {
            val (link, b) = board()
            b.copy("spread")
            b.named("spread 副本")
            assertEquals(mapOf("id" to "spread", "name" to "spread 副本"), link.calls(Rotation.COPY).single())
            b.rename("spread", "h:spread")
            b.named("spread")
            assertTrue("名字没变不发", link.calls(Rotation.RENAME).isEmpty())
            b.rename("spread", "h:spread")
            b.named("均摊")
            assertEquals(mapOf("id" to "spread", "name" to "均摊", "ifRev" to "h:spread"), link.calls(Rotation.RENAME).single())
            b.remove("night")
            assertTrue(link.calls(Rotation.DELETE).isEmpty())
            b.answer(true)
            assertEquals(mapOf("id" to "night"), link.calls(Rotation.DELETE).single())
            b.add("mine.rhai", "// 说明")
            b.named("mine")
            assertEquals(mapOf("source" to "// 说明", "name" to "mine"), link.calls(Rotation.ADD).single())
        }
}
