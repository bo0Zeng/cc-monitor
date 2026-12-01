package com.ccmonitor.mobile.ui.translate

import android.graphics.Bitmap
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.getBoundsInRoot
import androidx.compose.ui.test.isSelected
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.unit.dp
import androidx.navigation.compose.rememberNavController
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.ccmonitor.mobile.core.claude.link.CoreLink
import com.ccmonitor.mobile.core.claude.link.EMPTY_BOOK
import com.ccmonitor.mobile.core.claude.link.RecordLine
import com.ccmonitor.mobile.core.claude.link.Reply
import com.ccmonitor.mobile.core.claude.link.TabKind
import com.ccmonitor.mobile.core.claude.link.Transfer
import com.ccmonitor.mobile.core.claude.model.RecordUnits
import com.ccmonitor.mobile.core.claude.model.StreamItem
import com.ccmonitor.mobile.core.copy.copyText
import com.ccmonitor.mobile.core.ui.theme.AppTheme
import com.ccmonitor.mobile.core.wire.Wire
import com.ccmonitor.mobile.core.wire.gen.Alt
import com.ccmonitor.mobile.core.wire.gen.AltT
import com.ccmonitor.mobile.core.wire.gen.BatchAnswer
import com.ccmonitor.mobile.core.wire.gen.BatchLine
import com.ccmonitor.mobile.core.wire.gen.CellState
import com.ccmonitor.mobile.core.wire.gen.Changed
import com.ccmonitor.mobile.core.wire.gen.Failed
import com.ccmonitor.mobile.core.wire.gen.FeatureState
import com.ccmonitor.mobile.core.wire.gen.FileState
import com.ccmonitor.mobile.core.wire.gen.Inl
import com.ccmonitor.mobile.core.wire.gen.Lang
import com.ccmonitor.mobile.core.wire.gen.LangChoice
import com.ccmonitor.mobile.core.wire.gen.LineRecord
import com.ccmonitor.mobile.core.wire.gen.LinkLine
import com.ccmonitor.mobile.core.wire.gen.LiveCards
import com.ccmonitor.mobile.core.wire.gen.MachineDot
import com.ccmonitor.mobile.core.wire.gen.MachineState
import com.ccmonitor.mobile.core.wire.gen.MachineStateKind
import com.ccmonitor.mobile.core.wire.gen.MdBlock
import com.ccmonitor.mobile.core.wire.gen.PhoneMenu
import com.ccmonitor.mobile.core.wire.gen.PrefsReply
import com.ccmonitor.mobile.core.wire.gen.RecordCell
import com.ccmonitor.mobile.core.wire.gen.RecordCellPlugin
import com.ccmonitor.mobile.core.wire.gen.ResumeWhere
import com.ccmonitor.mobile.core.wire.gen.SessionBook
import com.ccmonitor.mobile.core.wire.gen.SessionBranch
import com.ccmonitor.mobile.core.wire.gen.Tab
import com.ccmonitor.mobile.core.wire.gen.Tier
import com.ccmonitor.mobile.core.wire.gen.TranslateAt
import com.ccmonitor.mobile.core.wire.gen.TranslateAtT
import com.ccmonitor.mobile.core.wire.gen.TranslateCell
import com.ccmonitor.mobile.core.wire.gen.TranslateLangs
import com.ccmonitor.mobile.core.wire.gen.TranslateNow
import com.ccmonitor.mobile.ui.claude.ChatHead
import com.ccmonitor.mobile.ui.claude.ClaudeReadingPane
import com.ccmonitor.mobile.ui.claude.LocalChatHead
import com.ccmonitor.mobile.ui.nav.MachineRowAt
import com.ccmonitor.mobile.ui.sessions.asks.NEEDS_ENTRY_TAG
import com.ccmonitor.mobile.ui.sessions.asks.NeedsEntryView
import com.ccmonitor.mobile.ui.sessions.record.ChatMore
import com.ccmonitor.mobile.ui.sessions.record.ChatTestTags
import com.ccmonitor.mobile.ui.sessions.record.ChatTopBar
import com.ccmonitor.mobile.ui.sessions.record.Renaming
import com.ccmonitor.mobile.ui.settings.Here
import com.ccmonitor.mobile.ui.settings.MachineSettings
import com.ccmonitor.mobile.ui.settings.SettingsTags
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.emptyFlow
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import com.ccmonitor.mobile.core.wire.gen.Prefs as WirePrefs
import com.ccmonitor.mobile.ui.settings.Prefs as PrefsSection

/**
 * 手机上「译」那一屏长什么样：直接画真的聊天屏顶栏、正文卡与「{machine} 上的偏好」那一节（不连后端，收发换替身、翻好的格是夹具），
 * translate 照登记处那一行的 `host` 接进三个口。三块：译好的 · 在译的 · 没译成的；截一张，点「看原文」再截一张；偏好那一节截一张
 * （存在 app 的外部文件目录 `translate-shots/`，`adb pull` 取）。判：「译」在「需手动」后、「终端」前；「看原文」点了变「看译文」；
 * 「译成」在那一节末尾。要模拟器（同 NeedsSheetShotTest）。
 */
@RunWith(AndroidJUnit4::class)
class TranslateShotTest {
    @get:Rule
    val compose = createComposeRule()

    private fun reply(
        id: String,
        text: String,
    ): LineRecord =
        Wire.bind<LineRecord>(
            mapOf(
                "agent" to "claude",
                "id" to id,
                "t" to "reply",
                "autoReply" to false,
                "draw" to "card",
                "human" to false,
                "blocks" to
                    listOf(
                        mapOf("type" to "prose", "doc" to mapOf("blocks" to listOf(mapOf("t" to "p", "k" to listOf(text))), "segs" to emptyList<Any>()), "more" to ""),
                    ),
            ),
        ) ?: error("夹具记录解不开")

    private fun cell(
        id: String,
        state: CellState,
    ) = TranslateCell(id, TranslateAt(TranslateAtT.PROSE, 0, 0), state)

    private val cells =
        listOf(
            cell("a1", CellState.Ready(Alt(AltT.PROSE, listOf(MdBlock.P(listOf(Inl.Text("夹具·这是译好的那一段：先读配置，再起后端，最后接上手机。"))))))),
            cell("a2", CellState.Pending(copyText("beTranslate.cell.pending"))),
            cell("a3", CellState.Failed(Failed("x", "夹具·原因", ""), copyText("beTranslate.cell.failed", "why" to "夹具·原因"))),
        )

    @Test
    fun translatedBlocksShowAndFlipToOriginal() {
        val link = ShotLink(TranslateNow(true, Lang.ZH, cells))
        val features = MutableStateFlow<List<FeatureState>?>(listOf(FeatureState.On("translate", Tier.OPTIONAL, listOf("sessions"))))
        val rowCells = MutableStateFlow(cells.associate { it.id to listOf(RecordCell(RecordCellPlugin.TRANSLATE, listOf(it))) })
        val head = ChatHead(link, "host-shot", "夹具机", "s1", features, rowCells)
        val units =
            RecordUnits.of(
                listOf(
                    reply("a1", "First read the config, then start the backend, and finally connect the phone."),
                    reply("a2", "The second paragraph is still being translated by the backend."),
                    reply("a3", "The third paragraph could not be translated this time."),
                ),
            )
        compose.setContent {
            ShotTheme {
                val nav = rememberNavController()
                translateFeature.host!!(nav) {
                    CompositionLocalProvider(LocalChatHead provides head) {
                        Column(Modifier.fillMaxSize()) {
                            TopBar(link, head)
                            ClaudeReadingPane(items = units.map { StreamItem.Card(it) }, modifier = Modifier.fillMaxSize())
                        }
                    }
                }
            }
        }
        compose.waitUntil(WALL_CEILING_MS) { compose.onAllNodesWithTag(TOGGLE_TAG).fetchSemanticsNodes().isNotEmpty() }
        compose.waitUntil(WALL_CEILING_MS) { compose.onAllNodesWithTag(NOTE_TAG).fetchSemanticsNodes().size == 2 }
        // 会话头槽：「译」摆在「需手动」后、「终端」前（同一条顶栏里从左到右）。
        val needs = compose.onNodeWithTag(NEEDS_ENTRY_TAG).getBoundsInRoot()
        val translate = compose.onNodeWithTag(HEAD_TAG).getBoundsInRoot()
        val terminal = compose.onNodeWithTag(ChatTestTags.TERMINAL).getBoundsInRoot()
        assertTrue("「译」在「需手动」右边：$needs · $translate", needs.right <= translate.left)
        assertTrue("「译」在「终端」左边：$translate · $terminal", translate.right <= terminal.left)
        shot("translate-on")
        compose.onNodeWithTag(TOGGLE_TAG).performClick()
        compose.waitForIdle()
        shot("translate-original")
        compose.onNodeWithText(copyText("translate.cell.translated")).assertExists()
    }

    /** 那台关了 translate：顶栏不出「译」、卡上不换树不带块尾、机器页那一行不出（照原文摆）。 */
    @Test
    fun featureOffShowsNothing() {
        val link = ShotLink(TranslateNow(true, Lang.ZH, cells))
        val features = MutableStateFlow<List<FeatureState>?>(listOf(FeatureState.Off("translate", Tier.OPTIONAL, listOf("sessions"))))
        val rowCells = MutableStateFlow(cells.associate { it.id to listOf(RecordCell(RecordCellPlugin.TRANSLATE, listOf(it))) })
        val head = ChatHead(link, "host-shot", "夹具机", "s1", features, rowCells)
        val units = RecordUnits.of(listOf(reply("a1", "Original words stay.")))
        compose.setContent {
            ShotTheme {
                translateFeature.host!!(rememberNavController()) {
                    CompositionLocalProvider(LocalChatHead provides head) {
                        Column(Modifier.fillMaxSize()) {
                            TopBar(link, head)
                            PrefsOf(link, features)
                            ClaudeReadingPane(items = units.map { StreamItem.Card(it) }, modifier = Modifier.fillMaxSize())
                        }
                    }
                }
            }
        }
        compose.waitUntil(WALL_CEILING_MS) { compose.onAllNodesWithText("Original words stay.").fetchSemanticsNodes().isNotEmpty() }
        compose.waitUntil(WALL_CEILING_MS) { compose.onAllNodesWithTag(SettingsTags.tab(TabKind.BG)).fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag(ChatTestTags.TERMINAL).assertExists()
        for (tag in listOf(HEAD_TAG, TOGGLE_TAG, NOTE_TAG, LANG_TAG)) compose.onNodeWithTag(tag).assertDoesNotExist()
    }

    /** 机器页的块：「译成」那一行摆在「{machine} 上的偏好」那一节末尾（分身会话那一行下面）。截一张。 */
    @Test
    fun langRowSitsAtEndOfMachinePrefs() {
        val link = ShotLink(TranslateNow(true, Lang.ZH, emptyList()))
        val features = MutableStateFlow<List<FeatureState>?>(listOf(FeatureState.On("translate", Tier.OPTIONAL, listOf("sessions"))))
        compose.setContent {
            ShotTheme {
                translateFeature.host!!(rememberNavController()) {
                    Column(Modifier.fillMaxSize().statusBarsPadding().padding(horizontal = 16.dp, vertical = 8.dp)) { PrefsOf(link, features) }
                }
            }
        }
        compose.waitUntil(WALL_CEILING_MS) { compose.onAllNodesWithText("夹具·中文").fetchSemanticsNodes().isNotEmpty() }
        // 偏好读回了（两行分段各有一格选中）再截，截的不是灰着的那一刻。
        compose.waitUntil(WALL_CEILING_MS) { compose.onAllNodes(isSelected()).fetchSemanticsNodes().size == 2 }
        val last = compose.onNodeWithTag(SettingsTags.tab(TabKind.BG)).getBoundsInRoot()
        val lang = compose.onNodeWithTag(LANG_TAG).getBoundsInRoot()
        assertTrue("「译成」在分身会话那一行下面：$last · $lang", last.bottom <= lang.top)
        shot("translate-settings")
    }

    /** 同 app 的底（`AppNavHost` 那一层 Surface）：主题的底色与字色，截出来的跟真屏一样。 */
    @Composable
    private fun ShotTheme(content: @Composable () -> Unit) {
        AppTheme { Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) { content() } }
    }

    /** 真的聊天屏顶栏（[ChatTopBar]）：需手动那一颗用夹具的字，会话头槽照登记处接进来的那几颗摆。 */
    @Composable
    private fun TopBar(
        link: CoreLink,
        head: ChatHead,
    ) {
        val scope = rememberCoroutineScope()
        val more = remember { ChatMore(link, "夹具机", scope, { "s1" }) { _, _ -> } }
        ChatTopBar(
            title = "夹具·会话标题",
            head = null,
            onTitle = {},
            onOpenDrawer = {},
            sid = "s1",
            terminal = null,
            onTerminal = {},
            onRotation = {},
            openDir = null,
            rename = Renaming(null) {},
            agents = null,
            needs = { NeedsEntryView("夹具·需手动 1", uncertain = false) {} },
            tools = head,
            more = more,
            endTitle = "",
        )
    }

    /** 真的「{machine} 上的偏好」那一节（[PrefsSection]），机器页的块照登记处摆在末尾。 */
    @Composable
    private fun PrefsOf(
        link: CoreLink,
        features: StateFlow<List<FeatureState>?>,
    ) {
        val scope = rememberCoroutineScope()
        val board = remember { MachineSettings(link, "夹具机", emptyFlow(), scope) }
        PrefsSection(Here("host-shot", "夹具机"), board, readable = true, MachineRowAt(link, "host-shot", "夹具机", features))
    }

    /** 机器页「译成」：接上那台读 `translate-lang-read` 摆选中项（标签是那台写好的），改了交 `translate-lang-set`。 */
    @Test
    fun langRowReadsAndSets() {
        val link = ShotLink(TranslateNow(true, Lang.ZH, emptyList()))
        val features = MutableStateFlow<List<FeatureState>?>(listOf(FeatureState.On("translate", Tier.OPTIONAL, listOf("sessions"))))
        compose.setContent {
            ShotTheme {
                translateFeature.host!!(rememberNavController()) {
                    translateFeature.machineBlocks.forEach { it(MachineRowAt(link, "host-shot", "夹具机", features)) }
                }
            }
        }
        compose.waitUntil(WALL_CEILING_MS) { compose.onAllNodesWithText("夹具·中文").fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithText("夹具·中文").performClick()
        compose.onNodeWithText("夹具·英文").performClick()
        compose.waitUntil(WALL_CEILING_MS) { link.asked.contains("translate-lang-set") }
        assertEquals(listOf("translate-lang-read", "translate-lang-set"), link.asked)
        compose.onNodeWithText("夹具·英文").assertExists()
    }

    private fun shot(name: String) {
        compose.waitForIdle()
        val img = InstrumentationRegistry.getInstrumentation().uiAutomation.takeScreenshot() ?: error("截屏没拿到")
        InstrumentationRegistry.getInstrumentation().targetContext.getExternalFilesDir("translate-shots")?.let { dir ->
            File(dir, "$name.png").outputStream().use { img.compress(Bitmap.CompressFormat.PNG, PNG_QUALITY, it) }
        }
    }

    /** 收发替身：`translate-want` · `translate-set` 答同一份此刻的样子，语言那两条答夹具的选项（交了哪个就选中哪个）；记下问了哪几条。 */
    private class ShotLink(
        private val now: TranslateNow,
    ) : CoreLink {
        val asked = mutableListOf<String>()
        private var lang = Lang.ZH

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
        ): Reply {
            asked += cmd
            return when (cmd) {
                "translate-lang-read", "translate-lang-set" -> {
                    (args?.get("lang") as? String)?.let { w -> lang = Lang.entries.first { it.wire == w } }
                    val choices = listOf(LangChoice(Lang.ZH, "夹具·中文"), LangChoice(Lang.EN, "夹具·英文"))
                    Reply.Ok(Wire.args(TranslateLangs(lang, choices)))
                }
                "prefs-read" -> Reply.Ok(Wire.args(PrefsReply(FileState.OK, null, null, null, PREFS, null)))
                else -> Reply.Ok(Wire.args(now))
            }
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

        /** 那台的偏好（夹具）：子会话 · 分身会话都「隐藏」。 */
        val PREFS = WirePrefs(emptyMap(), ResumeWhere.MANAGED, emptyMap(), emptyMap(), emptyMap(), emptyMap(), null, emptyList(), Tab.HIDE, Tab.HIDE)
    }
}
