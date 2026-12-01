package com.ccmonitor.mobile.core.claude.link

import com.ccmonitor.mobile.core.wire.gen.BookmarksEditReq
import com.ccmonitor.mobile.core.wire.gen.BookmarksEditReqOp
import com.ccmonitor.mobile.core.wire.gen.BookmarksReadReq
import com.ccmonitor.mobile.core.wire.gen.Commands
import com.ccmonitor.mobile.core.wire.gen.Failed
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.async
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** 书签归那台后端：手机按那台问 `bookmarks-read` / `-edit`（与桌面文件窗口同一形）· 照回包换 · 先发后到的不认 · 问不成出声 · 旧书签迁过去。 */
class BookmarksTest {
    private val asked = mutableListOf<Pair<String, Map<String, Any?>>>()

    /** 那台的替身：回 [dirs]；问的 `at` 里在 [dirs] 里的那几个各答一个下标（同后端：不在的不列）。 */
    private fun answering(dirs: List<String>): suspend (String, Map<String, Any?>) -> Reply =
        { cmd, args ->
            asked += cmd to args
            val at = (args["at"] as? List<*>).orEmpty().map { it as String }
            Reply.Ok(mapOf("dirs" to dirs, "here" to at.filter { it in dirs }.associateWith { dirs.indexOf(it).toDouble() }))
        }

    /** 🔴 每一问都带此刻那个目录（`at`），在不在书签里照回包的 `here` 认，手机不自己比。 */
    @Test
    fun `读 · 切换 · 删：入参与桌面同形、带此刻那个目录，在不在照那台答的`() =
        runTest {
            val shelf = BookmarkShelf(answering(listOf("/srv")))
            shelf.refresh("/srv")
            assertEquals(listOf("/srv"), shelf.dirs.value)
            assertEquals(mapOf("/srv" to 0L), shelf.here.value)
            shelf.toggle("/srv/")
            shelf.remove("/srv")
            assertEquals(
                listOf(
                    Bookmarks.READ to mapOf("at" to listOf("/srv")),
                    Bookmarks.EDIT to mapOf("op" to "toggle", "dirs" to listOf("/srv/"), "at" to listOf("/srv")),
                    Bookmarks.EDIT to mapOf("op" to "remove", "dirs" to listOf("/srv"), "at" to listOf("/srv")),
                ),
                asked,
            )
            shelf.refresh("/etc")
            assertTrue("那台没把它列进 here ⇒ 不在", shelf.here.value.isEmpty())
        }

    /** 命令名与入参只取生成的那一份：`op` 是生成的枚举，入参照 `Commands.*.args` 出。 */
    @Test
    fun `命令名与入参照生成的类型出`() {
        assertEquals(Commands.BookmarksRead.NAME, Bookmarks.READ)
        assertEquals(Commands.BookmarksEdit.NAME, Bookmarks.EDIT)
        assertEquals(Commands.BookmarksRead.args(BookmarksReadReq(listOf("/srv"))), Bookmarks.at("/srv"))
        assertEquals(Commands.BookmarksRead.args(BookmarksReadReq()), Bookmarks.at(null))
        assertEquals(
            Commands.BookmarksEdit.args(BookmarksEditReq(BookmarksEditReqOp.TOGGLE, listOf("/srv/"), listOf("/srv"))),
            Bookmarks.edit(BookmarksEditReqOp.TOGGLE, listOf("/srv/"), "/srv"),
        )
    }

    @Test
    fun `先发后到的回包不盖掉后发的；问不成说出来、手上那份不动`() =
        runTest {
            val slow = CompletableDeferred<Reply>()
            val shelf =
                BookmarkShelf { cmd, _ ->
                    if (cmd == Bookmarks.READ) slow.await() else Reply.Ok(mapOf("dirs" to listOf("/new")))
                }
            val first = async(start = CoroutineStart.UNDISPATCHED) { shelf.refresh("/new") }
            shelf.toggle("/new")
            slow.complete(Reply.Ok(mapOf("dirs" to listOf("/old"))))
            first.await()
            assertEquals(listOf("/new"), shelf.dirs.value)
            val failing =
                BookmarkShelf { _, _ -> Reply.Failed(Failed("io_failed", "书签读不出来", "")) }
            failing.refresh("/a")
            assertEquals("书签读不出来", failing.said.value)
            assertTrue(failing.dirs.value.isEmpty())
        }

    /** 写出去之后不知道成没成（超时 · 断在半路 · 撤了）⇒ 冷读一次那台，照读回的画；不说失败。 */
    @Test
    fun `切换不知道成没成：再读一次那台、照读回的画`() =
        runTest {
            val shelf =
                BookmarkShelf { cmd, args ->
                    asked += cmd to args
                    if (cmd == Bookmarks.EDIT) Reply.Unsure("与 box 的连接断开 · 结果未知", "") else Reply.Ok(mapOf("dirs" to listOf("/srv")))
                }
            shelf.refresh("/srv")
            asked.clear()
            shelf.toggle("/srv")
            assertEquals(listOf(Bookmarks.EDIT, Bookmarks.READ), asked.map { it.first })
            assertEquals(listOf("/srv"), shelf.dirs.value)
            assertNull(shelf.said.value)
        }

    @Test
    fun `撤销删除：一次 add，换上那台回的整份`() =
        runTest {
            val shelf = BookmarkShelf(answering(listOf("/a", "/b")))
            shelf.adopt(listOf("/a", "/b"))
            assertEquals(Bookmarks.EDIT to mapOf("op" to "add", "dirs" to listOf("/a", "/b")), asked.last())
            assertEquals(listOf("/a", "/b"), shelf.dirs.value)
            assertNull(Bookmarks.of(mapOf("dirs" to "x")))
        }
}
