package com.ccmonitor.mobile.core.claude.link

import com.ccmonitor.mobile.core.wire.gen.ArriveAsk
import com.ccmonitor.mobile.core.wire.gen.ArriveBy
import com.ccmonitor.mobile.core.wire.gen.BookmarksEditReqOp
import com.ccmonitor.mobile.core.wire.gen.Commands
import com.ccmonitor.mobile.core.wire.gen.Held
import com.ccmonitor.mobile.core.wire.gen.HereGroup
import com.ccmonitor.mobile.core.wire.gen.HlCode
import com.ccmonitor.mobile.core.wire.gen.LoginStartReq
import com.ccmonitor.mobile.core.wire.gen.Rewind
import com.ccmonitor.mobile.core.wire.gen.RewindHow
import com.ccmonitor.mobile.core.wire.gen.RewindWhen
import com.ccmonitor.mobile.core.wire.gen.RotEdit
import com.ccmonitor.mobile.core.wire.gen.RotEditAddValue
import com.ccmonitor.mobile.core.wire.gen.RotEditMoveValue
import com.ccmonitor.mobile.core.wire.gen.RotEditPruneValue
import com.ccmonitor.mobile.core.wire.gen.RotEditRemoveValue
import com.ccmonitor.mobile.core.wire.gen.RotEditResetValue
import com.ccmonitor.mobile.core.wire.gen.RotEditSameValue
import com.ccmonitor.mobile.core.wire.gen.RotEditSegValue
import com.ccmonitor.mobile.core.wire.gen.RotSeg
import com.ccmonitor.mobile.core.wire.gen.Tab
import com.ccmonitor.mobile.core.wire.gen.TerminalHost
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * 手机发出去的每条命令（`link/` 里写着命令名的那几处）：每个拼入参的口拼出来的那一份，照发出去的那一行（[Json.args]）写进跨语言金样
 * `mobile-requests.golden.json`；后端判据拿它逐份照那条命令的入参类型解（与分派同一个解码，`wire/typed_tests.rs`），解不开就红。
 * 金样跟这里算的不一样 ⇒ 重写金样、并红（提交新的那一份）。表里的命令与 `link/` 里写着的命令名两向相等：新加一条命令不进这张表就红。
 */
class SentRequestsTest {
    private val dir = RemotePath.of("/w")
    private val bin = RemotePath(byteArrayOf(0x2f, 0xff.toByte()))

    /** 命令名 ⇒ 每个拼入参的口拼出来的一份（不收入参、界面直接交空的那几条照它交的写）。 */
    private val sent: Map<String, List<Map<String, Any?>?>> =
        mapOf(
            AccountsList.COMMAND to listOf(AccountsList.args("claude"), AccountsList.args("")),
            AccountsSetDefault.COMMAND to listOf(AccountsSetDefault.args("a")),
            Bookmarks.READ to listOf(emptyMap()),
            Bookmarks.EDIT to
                listOf(
                    Bookmarks.edit(BookmarksEditReqOp.TOGGLE, listOf("/w")),
                    Bookmarks.edit(BookmarksEditReqOp.REMOVE, listOf("/w")),
                    Bookmarks.edit(BookmarksEditReqOp.ADD, listOf("/w", "/v")),
                ),
            FilesCreate.COMMAND to listOf(FilesCreate.args(dir, "a.txt")),
            FilesDeleteSession.COMMAND to listOf(FilesDeleteSession.args("s")),
            FilesFind.COMMAND to listOf(FilesFind.args(dir, "main")),
            FilesGrep.COMMAND to listOf(FilesGrep.args(bin, "main")),
            FilesHome.COMMAND to listOf(emptyMap()),
            FilesLs.COMMAND to listOf(FilesLs.args(bin), FilesLs.dirs("/w")),
            FilesMkdir.COMMAND to listOf(FilesMkdir.args(dir, "d")),
            FilesReadText.COMMAND to listOf(FilesReadText.args(bin, 262_144L)),
            FilesRename.COMMAND to listOf(FilesRename.args(dir, bin, "b")),
            FilesStat.COMMAND to listOf(FilesStat.args(bin)),
            FilesWriteText.COMMAND to listOf(FilesWriteText.args(dir, bin, "x", SHA)),
            Groups.COMMAND to listOf(Groups.ARGS),
            HistoryFacts.COMMAND to listOf(HistoryFacts.args("/p/s.jsonl"), HistoryFacts.bySid("0a1b2c3d-0000-4000-8000-000000000001")),
            HistoryBranch.COMMAND to listOf(HistoryBranch.args("/p/s.jsonl", 0L), HistoryBranch.args("/p/s.jsonl", 2L)),
            HistoryLines.COMMAND to listOf(HistoryLines.args("/p/s.jsonl", 0L, 10L), LineStart.args("/p/s.jsonl", 7L)),
            HistoryImage.COMMAND to listOf(HistoryImage.args("/p/s.jsonl", 120L, 0, "u-a")),
            HistoryAnnotate.COMMAND to
                listOf(
                    HistoryAnnotate.star("s", true),
                    HistoryAnnotate.rename("s", "t"),
                    HistoryAnnotate.rename("s", "  "),
                    HistoryAnnotate.autoAnswer("s", 5),
                    HistoryAnnotate.autoAnswer("s", 0),
                ),
            HiddenMove.COMMAND to listOf(HiddenMove.args("s", true, HIDDEN), HiddenMove.args("s", false, HIDDEN)),
            InSessionFind.COMMAND to listOf(InSessionFind.args("/p/s.jsonl", "q"), InSessionFind.args("/p/s.jsonl", "q", user = true)),
            SaidList.COMMAND to listOf(SaidList.args("/p/s.jsonl")),
            SessionAccount.COMMAND to listOf(SessionAccount.args("s")),
            SessionTasks.COMMAND to listOf(SessionTasks.args("s")),
            SessionsStop.COMMAND to listOf(SessionsStop.args(listOf("s"))),
            HistoryList.COMMAND to listOf(HistoryList.args(ListAsk()), HistoryList.args(ListAsk("q", 7, ListSort.CREATED, true)), HistoryList.args(ListAsk(sort = ListSort.ACTIVITY)), HistoryList.args(ListAsk(), "e.1.2")),
            HistoryRead.COMMAND to listOf(HistoryRead.args("/p/s.jsonl", 0L, 10L)),
            HistoryRun.COMMAND to listOf(HistoryRun.after("/p/s.jsonl", "r", 0L), HistoryRun.tail("/p/s.jsonl", "r"), HistoryRun.before("/p/s.jsonl", "r", 30L)),
            HistoryTail.COMMAND to listOf(HistoryTail.args("/p/s.jsonl", 50), HistoryTail.args("/p/s.jsonl", 50, Held("/p/s.jsonl", 3L, 30L, "m"))),
            Turns.COMMAND to listOf(Turns.cover("/p/s.jsonl", 30L), Turns.from("/p/s.jsonl", 30L)),
            TerminalEnd.COMMAND to listOf(TerminalEnd.args("t1")),
            SessionInterrupt.COMMAND to listOf(SessionInterrupt.args("s")),
            KeyAdd.COMMAND to listOf(KeyAdd.args("ssh-ed25519 AAAA k")),
            Login.CMD to listOf(Login.cmd("a")),
            Login.CANCEL to listOf(Login.cancel("j")),
            Login.OUT to listOf(Login.once("work")),
            Login.STATUS to listOf(Login.once("work")),
            Login.FINISH to listOf(Login.finish("j", "code")),
            Login.START to
                listOf(
                    Login.start(Login.account("a")),
                    Login.start(LoginStartReq.Mcp("claude", "a", "notes", null)),
                    Login.start(LoginStartReq.Mcp("claude", null, "notes", "/w")),
                ),
            NeedsAnswer.COMMAND to
                listOf(
                    NeedsAnswer.args("s", "q", "allow"),
                    NeedsAnswer.args("s", "q", "answer", note = "n", picks = mapOf("0" to NeedsPick(setOf("A"), " t "))),
                ),
            Profiles.READ to listOf(emptyMap()),
            ProseHl.COMMAND to listOf(ProseHl.args(listOf(HlCode(lang = "rust", x = "fn f() {}"), HlCode(lang = null, x = "a")))),
            QuotaRead.COMMAND to listOf(null),
            MachinePrefs.READ to listOf(null),
            MachinePrefs.SET to
                listOf(
                    MachinePrefs.tab(TabKind.CHILD, Tab.SHOW),
                    MachinePrefs.tab(TabKind.BG, Tab.HIDE),
                    MachinePrefs.model("work", "opus"),
                    MachinePrefs.model("work", null),
                ),
            Rotation.PLAN to listOf(Rotation.plan("s1"), Rotation.plan(null)),
            Rotation.JOIN to listOf(Rotation.join("s", null)),
            Rotation.SETTINGS to
                listOf(
                    Rotation.settings("x", Rotation.set("k", null, 1L), "r"),
                    Rotation.settings("x", Rotation.set("k", 0, null), "r"),
                    Rotation.settings("x", RotEdit.Seg(RotEditSegValue("caps", 1L, "5h", 0L, RotSeg("0:00", "10:00", 50.0))), "r"),
                    Rotation.settings("x", RotEdit.Seg(RotEditSegValue("caps", null, "5h", 1L, null)), "r"),
                    Rotation.settings("x", RotEdit.Seg(RotEditSegValue("caps", 0L, "5h", null, RotSeg("2000", "23", 0.0))), "r"),
                    Rotation.settings("x", RotEdit.Same(RotEditSameValue("caps", 0L, "7d", true)), "r"),
                    Rotation.settings("x", RotEdit.Move(RotEditMoveValue(0L, 2L)), "r"),
                    Rotation.settings("x", RotEdit.Add(RotEditAddValue("a")), "r"),
                    Rotation.settings("x", RotEdit.Remove(RotEditRemoveValue(1L)), "r"),
                    Rotation.settings("x", RotEdit.Reset(RotEditResetValue("close")), "r"),
                    Rotation.settings("x", RotEdit.Reset(RotEditResetValue("delay", 2L)), "r"),
                    Rotation.settings("x", RotEdit.Prune(RotEditPruneValue), "r"),
                ),
            Rotation.STRATEGIES to listOf(emptyMap()),
            Rotation.ADD to listOf(Rotation.add("x", "n"), Rotation.add(null, "n")),
            Rotation.COPY to listOf(Rotation.copy("x", "n")),
            Rotation.DELETE to listOf(Rotation.delete("x")),
            Rotation.RENAME to listOf(Rotation.rename("x", "n", "r")),
            Rotation.TZ to listOf(Rotation.tz("x", "Asia/Shanghai", "r")),
            Rotation.REWRITE to listOf(Rotation.rewrite("x", "r")),
            Rotation.TEMP to listOf(Rotation.move("s", "b", 1), Rotation.clearTemp("s"), Rotation.off("s", "a", true)),
            Rotation.USE_NOW to listOf(Rotation.useNow("s", "a")),
            Rotation.VIEW to
                listOf(
                    Rotation.view(RotWhere.Session("s"), 12),
                    Rotation.view(RotWhere.Strategy("x"), 12),
                ),
            SessionArrive.COMMAND to
                listOf(
                    SessionArrive.args(ArriveAsk(ArriveBy.Cwd("/w"), 3L, "w-cc", TerminalHost.TMUX)),
                    SessionArrive.args(ArriveAsk(ArriveBy.Sid("s"), 3L, null, null)),
                ),
            SessionCommandList.COMMAND to listOf(SessionCommandList.args("s")),
            ComposeHintAsk.COMMAND to listOf(ComposeHintAsk.args("s", "/c", 2, true)),
            SessionModel.COMMAND to listOf(SessionModel.args("s", "opus", null)),
            SessionOpenDir.COMMAND to listOf(SessionOpenDir.args("/w")),
            SessionOpenFacts.COMMAND to listOf(emptyMap()),
            SessionOpen.COMMAND to
                listOf(
                    SessionOpen.newIn("/w", "t", "claude", "hi"),
                    SessionOpen.newIn("/w", "t", "claude", "hi", account = "a", noRotation = true),
                    SessionOpen.resume("s"),
                    SessionOpen.look("demo"),
                    SessionOpen.shell("main", "~/w"),
                    SessionOpen.shell(null, "/w"),
                ),
            SessionPermission.COMMAND to listOf(SessionPermission.args("s", "plan")),
            SessionQueueCancel.COMMAND to listOf(SessionQueueCancel.args("s", "m")),
            SessionQueuePut.COMMAND to
                listOf(
                    SessionQueuePut.args("s", "m", "hi"),
                    SessionQueuePut.args("s", "m", "hi", listOf("i")),
                    SessionQueuePut.args("s", "m", "hi", rewind = Rewind("u", RewindHow.CODE_AND_CONVERSATION, RewindWhen.NOW)),
                ),
            SessionQueueRead.COMMAND to listOf(SessionQueueRead.args("s")),
            SessionRewindOptions.COMMAND to listOf(SessionRewindOptions.args("s", "u")),
            SessionsWhere.COMMAND to listOf(SessionsWhere.args("s")),
            TerminalPreview.COMMAND to listOf(TerminalPreview.args("t1")),
            TerminalsList.COMMAND to listOf(TerminalsList.args()),
        )

    @Test
    fun theGoldenIsWhatTheBuildersSend() {
        val want =
            sent.toSortedMap().entries.joinToString(",\n", "{\n", "\n}\n") { (cmd, all) ->
                "  ${Json.line(cmd)}: " + all.joinToString(",", "[", "]") { it?.let(Json::args) ?: "null" }
            }
        // 金样只比不写：不一样时现拼的那份落到 .build/golden/ 下同一路径，对过后 tests/scripts/bless-golden.sh 拷回。
        val rel = "tests/__fixtures__/$GOLDEN"
        if (File(Fixtures.repoRoot, rel).takeIf { it.isFile }?.readText() != want) {
            File(Fixtures.repoRoot, ".build/golden/$rel").apply { parentFile.mkdirs() }.writeText(want)
            error("$GOLDEN 跟这里拼出来的不一样：现拼的在 .build/golden/$rel，对过后跑 tests/scripts/bless-golden.sh")
        }
    }

    /** 新起 · 恢复都不交 `run`：放在哪由那台定（`default_run`），手机不替它选宿主。 */
    @Test
    fun newAndResumeLeaveTheHostToTheMachine() {
        val asks =
            listOf(
                SessionOpen.newIn("/w", "t", "claude", "hi"),
                SessionOpen.newIn("/w", "t", "claude", "hi", account = "a", noRotation = true),
                SessionOpen.resume("s"),
            )
        for (a in asks) assertTrue("这一份交了 run：${Json.args(a)}", "run" !in a)
    }

    /** 表与 `link/` 里取的命令名（生成的 `Commands.<命令>.NAME`，手写的字面不认，由 `CommandNameLiteralsTest` 拦）两向相等。 */
    @Test
    fun theTableCoversEveryCommandTheLinkNames() {
        val sources = LINK.listFiles { f -> f.extension == "kt" }!!.map { it.readText() }
        val byObject = Commands.ALL.values.associateBy { it::class.java.simpleName }
        val taken = Regex("""Commands\.(\w+)\.NAME""")
        val commands = sources.flatMap { s -> taken.findAll(s).map { byObject.getValue(it.groupValues[1]).name } }.toSortedSet()
        assertTrue("link/ 里一条命令名都没认出来 —— 本条在空转", commands.size > 20)
        assertEquals(commands, sent.keys.toSortedSet())
    }

    private companion object {
        const val GOLDEN = "mobile-requests.golden.json"
        val SHA = "ab".repeat(32)

        /** 隐藏组那份记录（那台 groups-here 带的那一形）。 */
        val HIDDEN = HereGroup("hidden", "hidden", 0L, 0L)

        val LINK = File(Fixtures.repoRoot, "src/mobile/core-claude/src/main/kotlin/com/ccmonitor/mobile/core/claude/link")
    }
}
