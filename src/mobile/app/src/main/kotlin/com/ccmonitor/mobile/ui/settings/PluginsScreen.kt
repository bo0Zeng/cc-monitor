package com.ccmonitor.mobile.ui.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.ccmonitor.mobile.core.claude.link.CoreLink
import com.ccmonitor.mobile.core.claude.link.Restarted
import com.ccmonitor.mobile.core.copy.copyText
import com.ccmonitor.mobile.core.ui.button.SecondaryButton
import com.ccmonitor.mobile.core.ui.dialog.DangerConfirmDialog
import com.ccmonitor.mobile.core.ui.icon.BackButton
import com.ccmonitor.mobile.core.ui.theme.LocalAppTokens
import com.ccmonitor.mobile.core.ui.theme.Touch
import com.ccmonitor.mobile.core.wire.gen.InterruptRow
import com.ccmonitor.mobile.core.wire.gen.LinkLine
import com.ccmonitor.mobile.link.Fetched
import com.ccmonitor.mobile.link.HostBackends
import com.ccmonitor.mobile.link.unreadableReply
import com.ccmonitor.mobile.ui.common.CopyDetailButton
import com.ccmonitor.mobile.ui.common.DashedBar
import com.ccmonitor.mobile.ui.common.MachineBar
import com.ccmonitor.mobile.ui.common.rememberHostLink
import com.ccmonitor.mobile.ui.nav.settingsGroupScreenInsets
import org.koin.compose.koinInject

/**
 * 设置 ·「插件」页：当前那台上每个可选插件一行（那台 `features-matrix` 的本机那一列，字照那台写的；内核不画），开关停在格的 `next`
 * （那台文件里那一份）；`next` 跟跑着的不一样 ⇒ 副字说重启后怎样、页底常驻条（`featuresPage.bar.pending` ＋ 重启）。
 * 每行底下：拒了的那一句红字，写了不知道成没成的那一句淡字。读写都在 [PluginsBoard]，这里只画。
 */
@Composable
fun PluginsScreen(
    here: Here,
    onBack: () -> Unit,
) {
    rememberHostLink(here.hostId, "plugins-${here.hostId}")
    val backends = koinInject<HostBackends>()
    val feed = remember(here.hostId) { backends.of(here.hostId) }
    val scope = rememberCoroutineScope()
    val board = remember(here.hostId) { PluginsBoard(feed, here.machine, scope) { restartSaid(feed.restart(), here.machine) } }
    PluginsPage(here, feed, board, onBack)
}

/** 重启那一趟的结局 ⇒ 条上那一句（成了 ⇒ `null`；核心的结局行认不出 ⇒ 读不懂那一句，同问答那一处）。 */
internal fun restartSaid(
    r: Restarted,
    machine: String,
): String? =
    when (r) {
        Restarted.Done -> null
        is Restarted.Failed -> r.said
        is Restarted.Unreadable -> unreadableReply(machine, "restart", r.raw).text
    }

/** 页本身（截图测直接画它，收发换替身）。 */
@Composable
internal fun PluginsPage(
    here: Here,
    link: CoreLink,
    board: PluginsBoard,
    onBack: () -> Unit,
    machineBar: @Composable () -> Unit = { MachineBar(here.hostId) },
) {
    val ui by board.state.collectAsState()
    val line by link.state.collectAsState()
    val down = line is LinkLine.Down
    Column(Modifier.fillMaxSize().settingsGroupScreenInsets().testTag(PluginsTags.SCREEN)) {
        Row(Modifier.padding(horizontal = 8.dp).heightIn(min = Touch.topBar), verticalAlignment = Alignment.CenterVertically) {
            BackButton(onBack)
            Text(copyText("featuresPage.nav.title"), style = MaterialTheme.typography.titleLarge)
        }
        // 顶栏下那一格：那台的连接态（离线 · 正在连 · 要更新 …），各屏同一条。
        machineBar()
        Column(
            Modifier
                .weight(1f)
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 16.dp, vertical = 8.dp),
        ) {
            Text(copyText("featuresPage.page.sub"), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            Text(
                here.machine,
                style = MaterialTheme.typography.labelMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.fillMaxWidth().padding(top = 8.dp, bottom = 4.dp),
            )
            ColumnBody(ui, board, down)
        }
        if (ui.pending) RestartBar(ui, enabled = !ui.restarting && !down, onRestart = board::restart)
    }
    ui.confirm?.let { RestartAsk(it, board) }
}

/** 那一列：读着 · 读不出（［重试］）· 说不清 / 读不懂那一句 · 可选插件那几行（没有 ⇒ 那一句）。 */
@Composable
private fun ColumnBody(
    ui: PluginsUi,
    board: PluginsBoard,
    down: Boolean,
) {
    when (val c = ui.column) {
        Fetched.Loading -> Faint(copyText("kit.state.reading"))
        is Fetched.Failed ->
            if (!down) {
                DashedBar(c.problem.text, copyText("front.act.retry"), board::reload, Modifier.testTag(PluginsTags.FAILED))
                CopyDetailButton(c.problem.text, c.problem.detail)
            }
        is Fetched.Got -> {
            ui.columnSaid?.let {
                Text(it, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.padding(vertical = 4.dp).testTag(PluginsTags.COLUMN_SAID))
            }
            val busy = ui.writing || ui.restarting || down
            val rows = ui.rows()
            if (rows.isEmpty() && ui.columnSaid == null) Faint(copyText("featuresPage.column.none"))
            rows.forEach { r -> PluginLine(r, busy) { board.toggle(r.name, it) } }
        }
    }
}

/** 重启前问到要打断的：kit 那一个确认框照摆那两行（字是那台写好的）。 */
@Composable
private fun RestartAsk(
    rows: List<InterruptRow>,
    board: PluginsBoard,
) {
    val sep = copyText("kit.text.sep")
    DangerConfirmDialog(
        title = { Text(copyText("backend.buildCells.restart")) },
        text = { Column(verticalArrangement = Arrangement.spacedBy(4.dp)) { rows.forEach { r -> Text((listOf(r.label) + r.items).joinToString(sep)) } } },
        confirm = copyText("backend.buildCells.restart"),
        onConfirm = board::confirmRestart,
        onDismiss = board::dismiss,
    )
}

/** 一个可选插件一行：那一格的 `title` · 那台写的那一句（缺东西 ⇒ 琥珀；拨了没生效 ⇒ 换成那一句）· 拒了的红字 · 不知道的淡字 · 行尾开关。 */
@Composable
private fun PluginLine(
    r: PluginRow,
    busy: Boolean,
    onToggle: (Boolean) -> Unit,
) {
    val tokens = LocalAppTokens.current
    Row(Modifier.fillMaxWidth().heightIn(min = Touch.rowDouble).testTag(PluginsTags.row(r.name)), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f).padding(end = 8.dp, top = 6.dp, bottom = 6.dp)) {
            Text(r.title, style = MaterialTheme.typography.bodyLarge)
            Text(r.sub, style = MaterialTheme.typography.bodySmall, color = if (r.gap) tokens.warn else MaterialTheme.colorScheme.onSurfaceVariant)
            r.refused?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = tokens.errorText) }
            // 不知道成没成：淡字，跟拒的分得开（开关已照重问读回的摆）。
            r.unsure?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant) }
        }
        Switch(checked = r.on, onCheckedChange = onToggle, enabled = !busy, modifier = Modifier.testTag(PluginsTags.switch(r.name)))
    }
}

/** 页底常驻条：拨了没生效那一句（重启没成 ⇒ 那一句）＋ 重启。 */
@Composable
private fun RestartBar(
    ui: PluginsUi,
    enabled: Boolean,
    onRestart: () -> Unit,
) {
    val tokens = LocalAppTokens.current
    HorizontalDivider()
    Row(
        Modifier
            .fillMaxWidth()
            .background(tokens.card)
            .padding(horizontal = 16.dp, vertical = 8.dp)
            .testTag(PluginsTags.BAR),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            ui.restartFailed ?: copyText("featuresPage.bar.pending"),
            style = MaterialTheme.typography.bodyMedium,
            color = if (ui.restartFailed != null) tokens.errorText else MaterialTheme.colorScheme.onSurface,
            modifier = Modifier.weight(1f).padding(end = 8.dp),
        )
        SecondaryButton(onClick = onRestart, enabled = enabled) { Text(copyText("restartNow.bar.action")) }
    }
}

@Composable
private fun Faint(text: String) {
    Text(text, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(vertical = 8.dp))
}

/** 测试标签（截图测按它找）。 */
object PluginsTags {
    const val SCREEN = "plugins-screen"
    const val FAILED = "plugins-failed"
    const val COLUMN_SAID = "plugins-column-said"
    const val BAR = "plugins-bar"

    fun row(name: String): String = "plugins-row-$name"

    fun switch(name: String): String = "plugins-switch-$name"
}
