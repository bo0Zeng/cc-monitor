package com.ccmonitor.mobile.ui.settings

import android.content.ActivityNotFoundException
import android.content.Intent
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.ccmonitor.mobile.BuildConfig
import com.ccmonitor.mobile.core.claude.link.TabKind
import com.ccmonitor.mobile.core.claude.link.deployFix
import com.ccmonitor.mobile.core.copy.copyText
import com.ccmonitor.mobile.core.data.repo.IdentityRepository
import com.ccmonitor.mobile.core.ui.icon.BackButton
import com.ccmonitor.mobile.core.ui.icon.Ph
import com.ccmonitor.mobile.core.ui.icon.PhIcon
import com.ccmonitor.mobile.core.ui.theme.LocalAppTokens
import com.ccmonitor.mobile.core.ui.theme.Touch
import com.ccmonitor.mobile.core.ui.theme.ink
import com.ccmonitor.mobile.core.wire.gen.FileState
import com.ccmonitor.mobile.core.wire.gen.LinkLine
import com.ccmonitor.mobile.core.wire.gen.Tab
import com.ccmonitor.mobile.core.wire.gen.Tone
import com.ccmonitor.mobile.link.HostBackends
import com.ccmonitor.mobile.ui.MOBILE_FEATURES
import com.ccmonitor.mobile.ui.common.AccountBadge
import com.ccmonitor.mobile.ui.common.CopyDetailButton
import com.ccmonitor.mobile.ui.common.DefaultTag
import com.ccmonitor.mobile.ui.common.MachineBar
import com.ccmonitor.mobile.ui.common.StatusDot
import com.ccmonitor.mobile.ui.common.barOf
import com.ccmonitor.mobile.ui.common.hostRowLook
import com.ccmonitor.mobile.ui.common.rememberHostLink
import com.ccmonitor.mobile.ui.nav.MachineRowAt
import com.ccmonitor.mobile.ui.nav.machineBlocksOn
import com.ccmonitor.mobile.ui.nav.settingsGroupScreenInsets
import org.koin.compose.koinInject

/** 当前那台（上次那台）：设置屏读写的就是它。 */
data class Here(
    val hostId: String,
    val machine: String,
)

/**
 * 设置屏：账号卡（点开 ⇒ 用量屏）＋ 机器与账号 · 那台上的偏好 · 外观 · 关于。读那台的几格全是回包（[MachineSettings]），手机只数自己的机器表与保险箱。
 * 「机器与账号」那几条住 [settingsEntries]，本屏只渲染。没有当前那台（还没连过）⇒ 账号卡与读那台的几行不画。
 */
@Composable
fun SettingsScreen(
    here: Here?,
    onBack: () -> Unit,
    onNavigate: (String) -> Unit,
    onUsage: () -> Unit,
) {
    Box(Modifier.fillMaxSize().settingsGroupScreenInsets()) {
        Column(Modifier.fillMaxSize()) {
            Row(Modifier.padding(horizontal = 8.dp).heightIn(min = Touch.topBar), verticalAlignment = Alignment.CenterVertically) {
                BackButton(onBack)
                Text(copyText("rsLib.settings.windowTitle"), style = MaterialTheme.typography.titleLarge)
            }
            Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 16.dp, vertical = 8.dp)) {
                if (here == null) Body(null, null, null, null, onNavigate) else MachineBody(here, onNavigate, onUsage)
            }
        }
    }
}

@Composable
private fun MachineBody(
    here: Here,
    onNavigate: (String) -> Unit,
    onUsage: () -> Unit,
) {
    rememberHostLink(here.hostId, "settings-${here.hostId}")
    val backends = koinInject<HostBackends>()
    val feed = remember(here.hostId) { backends.of(here.hostId) }
    val scope = rememberCoroutineScope()
    val board = remember(here.hostId) { MachineSettings(feed, here.machine, feed.changed, scope) }
    val link by feed.state.collectAsState()
    AccountCard(here, board, link, onOpen = onUsage)
    val rowAt = remember(here.hostId) { MachineRowAt(feed, here.hostId, here.machine, feed.features) }
    Body(here, board, readable(link), rowAt, onNavigate)
}

/** 读那台的几行此刻能不能读：离线 · 要装 / 要更新 · 正在连 / 装（成品条那一格是忙）⇒ 不能（灰着、不画旧值）。 */
private fun readable(link: LinkLine?): Boolean = link !is LinkLine.Down && link.deployFix() == null && barOf(link)?.tone != Tone.BUSY

@Composable
private fun Body(
    here: Here?,
    board: MachineSettings?,
    readable: Boolean?,
    /** 机器页的块交给插件的那一份；没有当前那台 ⇒ `null`。 */
    rowAt: MachineRowAt?,
    onNavigate: (String) -> Unit,
) {
    val keys by koinInject<IdentityRepository>().observeAll().collectAsState(initial = emptyList())
    SectionHead(copyText("mobSettings.section.machine"))
    // 属于可选插件的那几行照当前那台 hello 的插件开关摆（没有当前那台 · 还没接上过 ⇒ 全列）。
    val features = rowAt?.features?.collectAsState()?.value
    settingsEntries(features).forEach { e ->
        if (e.readsMachine && here == null) return@forEach
        val n =
            when (e.count) {
                EntryCount.KEYS -> keys.size
                null -> null
            }
        NavRow(e.icon, e.title, n?.toString(), enabled = !e.readsMachine || readable == true) { onNavigate(e.route) }
    }
    if (here != null && board != null && rowAt != null) Prefs(here, board, readable == true, rowAt)
    SectionHead(copyText("settingsPanel.nav.appearance"))
    val context = LocalContext.current
    NavRow(Ph.GearSix, copyText("mobSettings.entry.fontSize"), copyText("mobSettings.entry.fontSystem")) {
        // 字号用系统那一个：打开系统「显示」设置。
        try {
            context.startActivity(Intent(android.provider.Settings.ACTION_DISPLAY_SETTINGS).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        } catch (_: ActivityNotFoundException) {
            context.startActivity(Intent(android.provider.Settings.ACTION_SETTINGS).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        }
    }
    SectionHead(copyText("mobSettings.section.about"))
    Text(
        copyText("mobSettings.about.version", "version" to BuildConfig.VERSION_NAME),
        style = MaterialTheme.typography.bodyLarge,
        modifier = Modifier.fillMaxWidth().heightIn(min = Touch.rowSetting).padding(vertical = 16.dp),
    )
}

/**
 * 账号卡：那台的状态点 · 名字（点与机器列表同一颗，照那台的状态成品）；那台有事（离线 · 正在连 · 装 · 要更新 · 没装成）⇒ 机器条（各屏同一条）；
 * 通着无事 ⇒ 新会话默认号（号牌 · 名 ·「默认」）与它的用量那一格。
 */
@Composable
private fun AccountCard(
    here: Here,
    board: MachineSettings,
    link: LinkLine?,
    onOpen: () -> Unit,
) {
    val tokens = LocalAppTokens.current
    val ui by board.state.collectAsState()
    val shape = RoundedCornerShape(tokens.radius.m)
    val look = hostRowLook(link)
    Column(
        Modifier
            .fillMaxWidth()
            .padding(vertical = 8.dp)
            .background(tokens.card, shape)
            .border(1.dp, tokens.borderFaint, shape)
            .clickable(role = Role.Button, onClick = onOpen)
            .padding(16.dp)
            .testTag(SettingsTags.CARD),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            StatusDot(look.dot, look.word)
            Text(here.machine, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
        }
        if (barOf(link) == null) DefaultAccount(ui) else MachineBar(here.hostId)
    }
}

/** 通着：新会话默认号（号牌 · 名 ·「默认」）＋ 它的用量那一格（色照语气）。还没读到 ⇒ 不画。 */
@Composable
private fun DefaultAccount(ui: MachineSettingsUi) {
    val a = ui.accounts.firstOrNull { it.name == ui.defaultAccount } ?: return
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        AccountBadge(a.plate, a.color)
        Text(a.label, style = MaterialTheme.typography.bodyMedium)
        DefaultTag()
        Box(Modifier.weight(1f))
        ui.usage(a.name)?.let { UsageText(it.text, it.tone) }
    }
}

/** 用量那一格：用满 · 被拒 ⇒ 红；快满 · 超额在兜 ⇒ 琥珀；否则淡字（用量那几格只出 `plain` · `fail` · `warn`，别的三个照同类的那一支）。 */
@Composable
internal fun UsageText(
    text: String,
    tone: Tone,
) {
    Text(text, style = MaterialTheme.typography.bodySmall, color = tone.ink(MaterialTheme.colorScheme.onSurfaceVariant))
}

/**
 * 「{machine} 上的偏好」：子会话 · 分身会话两行分段，拨了马上存（[MachineSettings.setTab]）。
 * 读不懂那份文件 ⇒ 段顶一条红条（那一句 ＋ 复制详情），两行照那台照答的值画、照常能改。读不了那台 ⇒ 灰着、不画选中。
 * `internal`：机器页那几块的设备测（`TranslateShotTest`）直接画这一节，核插件那一行摆在节末。
 */
@Composable
internal fun Prefs(
    here: Here,
    board: MachineSettings,
    readable: Boolean,
    rowAt: MachineRowAt,
) {
    val ui by board.state.collectAsState()
    SectionHead(copyText("mobSettings.section.prefs", "machine" to here.machine))
    // 机器页的块：照登记处各行的 `machineBlocks` 摆在这一节末尾，只摆那台说开着的（[machineBlocksOn]）。
    val on by rowAt.features.collectAsState()
    val p = ui.prefs?.takeIf { readable }
    if (p?.state == FileState.UNREADABLE) {
        val text = listOfNotNull(copyText("machinePrefs.read.failed"), p.reason).joinToString(copyText("kit.text.sep"))
        Column(
            Modifier
                .fillMaxWidth()
                .padding(vertical = 4.dp)
                .border(1.dp, MaterialTheme.colorScheme.error, RoundedCornerShape(LocalAppTokens.current.radius.m))
                .padding(12.dp),
        ) {
            Text(text, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium)
            CopyDetailButton(text, p.detail)
        }
    }
    if (readable) ui.prefsFailed?.let { Text(it.text, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodySmall) }
    TabKind.entries.forEach { kind ->
        TabRow(kind, if (readable) ui.shown(kind) else null, ui.notSaved[kind]?.takeIf { readable }, enabled = readable && ui.prefs != null) { board.setTab(kind, it) }
    }
    machineBlocksOn(MOBILE_FEATURES, on).forEach { it(rowAt) }
}

@Composable
private fun TabRow(
    kind: TabKind,
    shown: Tab?,
    notSaved: String?,
    enabled: Boolean,
    onPick: (Tab) -> Unit,
) {
    Row(Modifier.fillMaxWidth().heightIn(min = Touch.rowDouble).alpha(if (enabled) 1f else LocalAppTokens.current.disabledAlpha), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f).padding(end = 8.dp)) {
            Text(MachineSettings.tabLabel(kind), style = MaterialTheme.typography.bodyLarge)
            Text(MachineSettings.tabTip(kind), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            notSaved?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.error) }
        }
        val choices = listOf(Tab.SHOW to copyText("sessionHead.act.display"), Tab.HIDE to copyText("history.menu.hide"))
        SingleChoiceSegmentedButtonRow(Modifier.testTag(SettingsTags.tab(kind))) {
            choices.forEachIndexed { i, (v, label) ->
                SegmentedButton(
                    selected = shown == v,
                    onClick = { onPick(v) },
                    enabled = enabled,
                    shape = SegmentedButtonDefaults.itemShape(i, choices.size),
                    icon = {},
                ) { Text(label) }
            }
        }
    }
}

@Composable
private fun SectionHead(title: String) {
    Text(
        title,
        style = MaterialTheme.typography.labelMedium,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.fillMaxWidth().padding(top = 16.dp, bottom = 4.dp),
    )
}

/** 一行去处：图标 · 名字 · 行尾的字 · caret（56 dp）。[enabled] 为假 ⇒ 主字灰、点不了。 */
@Composable
internal fun NavRow(
    icon: Ph,
    title: String,
    trail: String? = null,
    enabled: Boolean = true,
    onClick: () -> Unit,
) {
    val faint = MaterialTheme.colorScheme.onSurfaceVariant
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = Touch.rowSetting)
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        val dim = Modifier.alpha(if (enabled) 1f else LocalAppTokens.current.disabledAlpha)
        PhIcon(icon, contentDescription = null, size = Touch.iconInline, tint = faint, modifier = dim)
        Text(title, style = MaterialTheme.typography.bodyLarge, modifier = Modifier.weight(1f).then(dim))
        trail?.let { Text(it, style = MaterialTheme.typography.bodyMedium, color = faint) }
        PhIcon(Ph.CaretRight, contentDescription = null, size = Touch.iconInline, tint = faint)
    }
}

/** 测试标签（冒烟按它点）。 */
object SettingsTags {
    const val CARD = "settings-card"

    fun tab(kind: TabKind): String = "settings-tab-" + kind.name.lowercase()
}
