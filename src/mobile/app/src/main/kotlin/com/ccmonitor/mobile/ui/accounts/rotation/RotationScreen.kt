package com.ccmonitor.mobile.ui.accounts.rotation

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.ccmonitor.mobile.core.copy.copyText
import com.ccmonitor.mobile.core.ui.Glyphs
import com.ccmonitor.mobile.core.ui.button.SecondaryButton
import com.ccmonitor.mobile.core.ui.feedback.LocalAppSnackbar
import com.ccmonitor.mobile.core.ui.feedback.Notice
import com.ccmonitor.mobile.core.ui.theme.LocalAppTokens
import com.ccmonitor.mobile.core.wire.gen.LinkLine
import com.ccmonitor.mobile.link.HostBackends
import com.ccmonitor.mobile.ui.common.CopyDetailButton
import com.ccmonitor.mobile.ui.common.MachineBar
import com.ccmonitor.mobile.ui.common.rememberHostLink
import kotlinx.coroutines.launch
import org.koin.compose.koinInject

/**
 * 轮换屏：竖着排。会话里：提示 ·「轮换」开关 · 分到的号 · 理由 · 同池（点会话名跳过去）· 顺序折在「号的先后」；
 * 设置 → 机器与账号 → 轮换（[sid] 为 `null`）：「本机用」· 池子卡 · 看哪份的下拉 · 说明 · 提示 · 轮换账号 · 总体设置 · 模拟。
 * 两处进来是同一屏。
 * 画的全是那台的回包（[RotationBoard]）；这里只排版、把手势交给它。
 */
@Composable
fun RotationScreen(
    hostId: String,
    sid: String?,
    machine: String,
    onBack: () -> Unit,
    /** 提示里的［看代码］· 旧格式那几份：用文件屏开（[path] 是那台上的全路径）。 */
    onOpenFile: (String) -> Unit,
    /** 同池那一行点会话名：跳到那条会话的聊天屏。 */
    onGoSession: (String) -> Unit,
) {
    rememberHostLink(hostId, "rotation-$hostId")
    val backends = koinInject<HostBackends>()
    val feed = remember(hostId) { backends.of(hostId) }
    val scope = rememberCoroutineScope()
    val board = remember(hostId, sid) { RotationBoard(feed, sid, machine, scope, feed.changed) }
    val ui by board.state.collectAsState()
    val linkState by feed.state.collectAsState()
    // 会话那一形顶栏第二行：那台写好的会话名（`rotation-view` 的 `title`）。
    val title = ui.view?.title.orEmpty()
    val snackbar = LocalAppSnackbar.current
    LaunchedEffect(ui.failure) {
        ui.failure?.let {
            snackbar.show(Notice(it.text, it.detail))
            board.failureShown()
        }
    }
    Scaffold(
        topBar = { RotTopBar(if (sid == null) copyText("rot.top.here", "machine" to machine) else title, onBack) },
    ) { inner ->
        Column(
            Modifier
                .fillMaxSize()
                .padding(inner)
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 16.dp, vertical = 12.dp)
                .testTag(RotTags.SCREEN),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            // 那台的状态只由机器条说（离线不画旧数）。
            MachineBar(hostId)
            val down = linkState as? LinkLine.Down
            when {
                down != null -> Unit
                !ui.loaded -> Skeleton(sid != null)
                else -> {
                    ui.readFailed?.let { ReadFailed(it.text, it.detail) { scope.launch { board.refresh() } } }
                    BoardBody(ui, board, sid, onOpenFile, onGoSession)
                }
            }
        }
    }
    RotAsks(ui, board)
}

/** 读到了才画。会话 ⇒ 顺序（不轮换也画：号照那台排、点开照样立即用）；设置页 ⇒ 号牌 · 总体设置（说明写在开关旁边），不轮换 ⇒ 只剩第一行和一行灰字。 */
@Composable
private fun BoardBody(
    ui: RotationUi,
    board: RotationBoard,
    sid: String?,
    onOpenFile: (String) -> Unit,
    /** 同池那一行点会话名：跳到那条会话的聊天屏。 */
    onGoSession: (String) -> Unit,
) {
    if (sid != null) {
        // 会话那一块：开关 · 分到的号 · 理由 · 同池；顺序折在「更多」（读不出 ⇒ 上次所知的照画、拿不起，红条在上面）。
        val view = ui.view ?: return
        Hints(ui, view, board, onOpenFile)
        SeatBlock(ui, view, board, onGoSession) { Order(ui, view, board, offline = ui.readFailed != null) }
        Spacer(Modifier.height(24.dp))
        return
    }
    PlanRow(ui, board)
    ui.pool?.let { pool ->
        Hints(ui, pool, board, onOpenFile)
        PoolCards(pool)
    }
    FirstRow(ui, board)
    val view = ui.view ?: return
    Hints(ui, view, board, onOpenFile)
    if (view.strategy != null) {
        Cards(ui, view, board)
        val all = view.board.all
        if (all.isNotEmpty()) {
            RotHeader(copyText("rot.h.all"))
            all.forEach { CellRows(ui, board, it, null) }
        }
        Simulation(ui, view, board)
    }
    Spacer(Modifier.height(24.dp))
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun RotTopBar(
    second: String,
    onBack: () -> Unit,
) {
    TopAppBar(
        navigationIcon = {
            IconButton(onClick = onBack, modifier = Modifier.semantics { contentDescription = copyText("mobKit.act.back") }) {
                Text(Glyphs.BACK, style = MaterialTheme.typography.titleLarge)
            }
        },
        title = {
            Column {
                Text(copyText("machinePage.tab.rot"), style = MaterialTheme.typography.titleMedium)
                if (second.isNotEmpty()) {
                    Text(second, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
        },
    )
}

/** 头一回读：骨架占位，不转圈（会话 ⇒ 顺序一块；设置页 ⇒ 号牌 · 总体设置 · 模拟）。 */
@Composable
private fun Skeleton(session: Boolean) {
    val c = MaterialTheme.colorScheme.surfaceContainerHigh
    Box(Modifier.fillMaxWidth().height(48.dp).background(c, RoundedCornerShape(6.dp)))
    Box(Modifier.fillMaxWidth(0.9f).height(12.dp).background(c, RoundedCornerShape(3.dp)))
    val blocks = if (session) listOf(copyText("rot.h.order") to 240.dp) else listOf(copyText("rot.h.cards") to 72.dp, copyText("rot.h.all") to 72.dp, copyText("rot.h.sim") to 160.dp)
    blocks.forEach { (h, tall) ->
        RotHeader(h)
        Box(Modifier.fillMaxWidth().height(tall).background(c, RoundedCornerShape(6.dp)))
    }
}

/** 无法读取：红条写那台的那一句 ·［复制详情］·［重试］。 */
@Composable
private fun ReadFailed(
    text: String,
    detail: String,
    retry: () -> Unit,
) {
    NoteBox(NoteTone.ERROR, Modifier.testTag(RotTags.READ_FAILED)) {
        Text(text, style = MaterialTheme.typography.bodyMedium)
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End, verticalAlignment = Alignment.CenterVertically) {
            CopyDetailButton(text, detail)
            SecondaryButton(onClick = retry) { Text(copyText("front.act.retry")) }
        }
    }
}

/** 一块的小标题（左字，右边一句灰字 ＋ 按钮）；给了 [onClick] ⇒ 整行点开 / 收起（「更多」那一行）。 */
@Composable
internal fun RotHeader(
    text: String,
    note: String? = null,
    modifier: Modifier = Modifier,
    onClick: (() -> Unit)? = null,
    trailing: @Composable () -> Unit = {},
) {
    val tap = onClick?.let { Modifier.clickable(onClick = it) } ?: Modifier
    Row(modifier.fillMaxWidth().then(tap).padding(top = 8.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(text, style = MaterialTheme.typography.labelLarge, modifier = Modifier.weight(1f))
        note?.let { Text(it, style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.onSurfaceVariant) }
        trailing()
    }
}

/** 带颜色的一块（提示 · 红条）：左边一道色条，底照语气。 */
@Composable
internal fun NoteBox(
    tone: NoteTone,
    modifier: Modifier = Modifier,
    content: @Composable () -> Unit,
) {
    val ink = toneInk(tone)
    Column(
        modifier
            .fillMaxWidth()
            .background(ink.copy(alpha = 0.10f), RoundedCornerShape(6.dp))
            .border(1.dp, ink.copy(alpha = 0.45f), RoundedCornerShape(6.dp))
            .padding(horizontal = 12.dp, vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) { content() }
}

@Composable
internal fun toneInk(tone: NoteTone) =
    when (tone) {
        NoteTone.ERROR -> MaterialTheme.colorScheme.error
        NoteTone.WARN -> LocalAppTokens.current.warn
        NoteTone.INFO -> MaterialTheme.colorScheme.primary
    }

/** 给冒烟与 UI 测试认的 tag（与字解耦）。 */
object RotTags {
    const val SCREEN = "rot-screen"
    const val PICK = "rot-pick"
    const val MORE = "rot-more"
    const val EDIT = "rot-edit"
    const val ROW = "rot-row"
    const val READ_FAILED = "rot-read-failed"
    const val CARD = "rot-card"
    const val LANE = "rot-lane"
    const val TOP = "rot-top"
    const val FIRST = "rot-first"
    const val SEAT = "rot-seat"
    const val JOIN = "rot-join"
    const val WHY = "rot-why"
    const val MATES = "rot-mates"
    const val SEAT_MORE = "rot-seat-more"
    const val PLAN = "rot-plan"
    const val HOLD = "rot-hold"
    const val POOL = "rot-pool"
}
