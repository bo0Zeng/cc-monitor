package com.ccmonitor.mobile.ui.settings

import android.graphics.Bitmap
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.ccmonitor.mobile.core.claude.link.CoreLink
import com.ccmonitor.mobile.core.claude.link.EMPTY_BOOK
import com.ccmonitor.mobile.core.claude.link.RecordLine
import com.ccmonitor.mobile.core.claude.link.Reply
import com.ccmonitor.mobile.core.claude.link.Transfer
import com.ccmonitor.mobile.core.copy.copyText
import com.ccmonitor.mobile.core.ui.theme.AppTheme
import com.ccmonitor.mobile.core.wire.gen.BatchAnswer
import com.ccmonitor.mobile.core.wire.gen.BatchLine
import com.ccmonitor.mobile.core.wire.gen.Changed
import com.ccmonitor.mobile.core.wire.gen.LinkLine
import com.ccmonitor.mobile.core.wire.gen.LiveCards
import com.ccmonitor.mobile.core.wire.gen.MachineDot
import com.ccmonitor.mobile.core.wire.gen.MachineState
import com.ccmonitor.mobile.core.wire.gen.MachineStateKind
import com.ccmonitor.mobile.core.wire.gen.PhoneMenu
import com.ccmonitor.mobile.core.wire.gen.SessionBook
import com.ccmonitor.mobile.core.wire.gen.SessionBranch
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File

/**
 * 设置 ·「插件」页长什么样：直接画真的那一页（[PluginsPage]），收发换替身、矩阵是夹具。
 * 截三张（存在 app 的外部文件目录 `plugins-shots/`，`adb pull` 取）：刚读到 · 拨关一个之后（那一行换字、页底一条）· 重启前问到要打断的那一框。
 * 判：内核不画、可选的拨得动；拨了交的是整份关着的；写成后重问、照读回的 `next` 出条（条上是 `featuresPage.bar.pending`）。要模拟器（同 TranslateShotTest）。
 */
@RunWith(AndroidJUnit4::class)
class PluginsShotTest {
    @get:Rule
    val compose = createComposeRule()

    @Test
    fun pageTogglesAndAsksBeforeRestart() {
        val link = ShotLink()
        compose.setContent {
            AppTheme {
                Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
                    val scope = rememberCoroutineScope()
                    val board = remember { PluginsBoard(link, "夹具机", scope) { null } }
                    PluginsPage(Here("host-shot", "夹具机"), link, board, onBack = {}, machineBar = {})
                }
            }
        }
        compose.waitUntil(WALL_CEILING_MS) { compose.onAllNodesWithTag(PluginsTags.row("translate")).fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag(PluginsTags.row("sessions")).assertDoesNotExist()
        compose.onNodeWithTag(PluginsTags.switch("translate")).assertIsEnabled()
        compose.onNodeWithTag(PluginsTags.BAR).assertDoesNotExist()
        shot("mobile-plugins")
        compose.onNodeWithTag(PluginsTags.switch("translate")).performClick()
        compose.waitUntil(WALL_CEILING_MS) { compose.onAllNodesWithTag(PluginsTags.BAR).fetchSemanticsNodes().isNotEmpty() }
        assertEquals(listOf("translate", "plan"), link.sets.single())
        compose.onNodeWithText(copyText("featuresPage.bar.pending")).assertExists()
        compose.onNodeWithText(copyText("featuresPage.cell.willOff")).assertExists()
        shot("mobile-plugins-pending")
        compose.onNodeWithText(copyText("restartNow.bar.action")).performClick()
        compose.waitUntil(WALL_CEILING_MS) { compose.onAllNodesWithText(copyText("backend.buildCells.restart")).fetchSemanticsNodes().isNotEmpty() }
        shot("mobile-plugins-restart-ask")
    }

    /** 那一列说不清（那台要更新）：只摆那一句，没有行。 */
    @Test
    fun aSilentColumnShowsOnlyItsLine() {
        val link = ShotLink(silent = true)
        compose.setContent {
            AppTheme {
                Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
                    val scope = rememberCoroutineScope()
                    val board = remember { PluginsBoard(link, "夹具机", scope) { null } }
                    PluginsPage(Here("host-shot", "夹具机"), link, board, onBack = {}, machineBar = {})
                }
            }
        }
        compose.waitUntil(WALL_CEILING_MS) { compose.onAllNodesWithTag(PluginsTags.COLUMN_SAID).fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag(PluginsTags.row("translate")).assertDoesNotExist()
        shot("mobile-plugins-silent")
    }

    private fun shot(name: String) {
        compose.waitForIdle()
        val img = InstrumentationRegistry.getInstrumentation().uiAutomation.takeScreenshot() ?: error("截屏没拿到")
        InstrumentationRegistry.getInstrumentation().targetContext.getExternalFilesDir("plugins-shots")?.let { dir ->
            File(dir, "$name.png").outputStream().use { img.compress(Bitmap.CompressFormat.PNG, PNG_QUALITY, it) }
        }
    }

    /** 收发替身：矩阵答夹具的一列（内核 · 开着 · 关着 · 缺东西；插件名与档照后端登记处）；`features-set` 记下交的、答那一句；会打断什么答一行。 */
    private class ShotLink(
        private val silent: Boolean = false,
    ) : CoreLink {
        val sets = mutableListOf<List<*>>()

        private fun cell(
            name: String,
            state: String,
            said: String,
            tier: String = "optional",
            code: String? = null,
        ) = mapOf("name" to name, "title" to "夹具·$name", "tier" to tier, "next" to (name !in fileOff), "state" to state, "said" to said) + (code?.let { mapOf("code" to it) } ?: emptyMap())

        /** 那台文件里关着的（格的 `next`）：写只改它，跑着的不变（重启才换）。 */
        private var fileOff: List<*> = listOf("plan")

        private val column: Map<String, Any?>
            get() =
                if (silent) {
                    mapOf("machine" to "本机", "said" to "夹具·要更新 · 插件开关不可用", "cells" to emptyList<Any>())
                } else {
                    mapOf(
                        "machine" to "本机",
                        "cells" to
                            listOf(
                                cell("sessions", "on", "夹具·在用 · 内核", tier = "core"),
                                cell("accounts", "on", "夹具·在用 · 内核", tier = "core"),
                                cell("files", "on", "夹具·在用 · 内核", tier = "core"),
                                cell("translate", "on", "夹具·在用 · 可停用"),
                                cell("plan", "off", "夹具·已停用 · 未加载"),
                                cell("assets", "gap", "夹具·这台缺东西", code = "no_display"),
                            ),
                    )
                }

        override val state: StateFlow<LinkLine?> =
            MutableStateFlow(
                LinkLine.Up(
                    1L,
                    MachineState(
                        name = "夹具机",
                        state = MachineStateKind.UP,
                        dot = MachineDot.UP,
                        linked = true,
                        offline = false,
                        askSummary = true,
                        reason = null,
                        stage = null,
                        version = null,
                        os = null,
                        word = "",
                        said = "",
                        offlineSaid = "",
                        heldSaid = "",
                        withdrawHeld = "",
                        rewindHeld = "",
                        fixes = emptyList(),
                        seenHostKey = null,
                        expectedHostKey = null,
                        detail = null,
                    ),
                ),
            )
        override val offline: StateFlow<String> = MutableStateFlow("")
        override val table: StateFlow<SessionBook> = MutableStateFlow(EMPTY_BOOK)
        override val lines: SharedFlow<RecordLine> = MutableSharedFlow()
        override val live: SharedFlow<LiveCards> = MutableSharedFlow()
        override val branches: SharedFlow<SessionBranch> = MutableSharedFlow()
        override val changed: SharedFlow<Changed> = MutableSharedFlow()
        override val epoch: StateFlow<Long> = MutableStateFlow(0L)
        override val batches: SharedFlow<BatchLine> = MutableSharedFlow()
        override val working: StateFlow<Boolean> = MutableStateFlow(false)

        override suspend fun call(
            cmd: String,
            args: Map<String, Any?>?,
            withinMs: Long,
        ): Reply =
            when (cmd) {
                "features-matrix" -> Reply.Ok(mapOf("columns" to listOf(column)))
                "features-set" -> {
                    sets += args?.get("off") as List<*>
                    fileOff = sets.last()
                    Reply.Ok(mapOf("said" to "夹具·已写入"))
                }
                "machine-interrupts" ->
                    Reply.Ok(
                        mapOf(
                            "relayedSessions" to 1,
                            "relayedMaybe" to 0,
                            "liveStreams" to 1,
                            "forwards" to 0,
                            "rows" to listOf(mapOf("label" to "夹具·中断", "items" to listOf("夹具·会话甲"))),
                        ),
                    )
                else -> Reply.LinkDown
            }

        override suspend fun transfer(
            how: Transfer,
            withinMs: Long,
            moved: (Long, Long) -> Unit,
        ): Reply = Reply.LinkDown

        override fun resumed(): List<BatchLine> = emptyList()

        override suspend fun batch(want: Map<String, Any?>): Long = 0L

        override fun batchAnswer(
            id: Long,
            answer: BatchAnswer?,
        ) = Unit

        override fun batchStop(id: Long) = Unit

        override fun picks(rows: List<Any?>): PhoneMenu? = null

        override fun reconnect() = Unit
    }

    private companion object {
        const val WALL_CEILING_MS = 300_000L
        const val PNG_QUALITY = 100
    }
}
