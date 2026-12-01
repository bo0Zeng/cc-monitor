package com.ccmonitor.mobile.ui.translate

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.ccmonitor.mobile.core.claude.link.featureOn
import com.ccmonitor.mobile.core.claude.link.seen
import com.ccmonitor.mobile.core.copy.copyText
import com.ccmonitor.mobile.core.ui.button.SecondaryButton
import com.ccmonitor.mobile.core.ui.icon.Ph
import com.ccmonitor.mobile.core.ui.icon.PhIcon
import com.ccmonitor.mobile.core.ui.theme.LocalAppTokens
import com.ccmonitor.mobile.core.ui.theme.monoSmall
import com.ccmonitor.mobile.core.wire.gen.Changed
import com.ccmonitor.mobile.core.wire.gen.Doc
import com.ccmonitor.mobile.core.wire.gen.TranslateLangs
import com.ccmonitor.mobile.ui.claude.ChatHead
import com.ccmonitor.mobile.ui.claude.LocalProsePorts
import com.ccmonitor.mobile.ui.claude.ProseAt
import com.ccmonitor.mobile.ui.claude.ProseShow
import com.ccmonitor.mobile.ui.nav.FeatureHost
import com.ccmonitor.mobile.ui.nav.MachineBlock
import com.ccmonitor.mobile.ui.nav.MachineRowAt
import com.ccmonitor.mobile.ui.sessions.record.LocalHeadTools
import kotlinx.coroutines.flow.filterIsInstance
import kotlinx.coroutines.launch

/**
 * translate 登记处那一行的 `host`：往两个口各接一样 —— 会话头槽一颗「译」· 正文格口（译文那一格与「看原文 / 看译文」）；
 * 机器页那一行「译成」另登在 `machineBlocks`（[langBlock]）。那台 hello 说 translate 没开 ⇒ 都不出（格口不交、照原树）。
 */
val translateHost: FeatureHost = { _, content -> TranslateHost(content) }

@Composable
private fun TranslateHost(content: @Composable () -> Unit) {
    val scope = rememberCoroutineScope()
    val phone = remember { TranslatePhone(scope, RealTranslateIo) }
    CompositionLocalProvider(
        LocalTranslatePhone provides phone,
        LocalHeadTools provides LocalHeadTools.current + headTool,
        LocalProsePorts provides LocalProsePorts.current + prosePort,
    ) { content() }
}

/** 这一个进程的那一份（登记处那一行的 `host` 递下来）。 */
private val LocalTranslatePhone = staticCompositionLocalOf<TranslatePhone?> { null }

private val headTool: @Composable (ChatHead) -> Unit = { TranslateHead(it) }
private val prosePort: @Composable (ProseAt, Doc) -> ProseShow? = { at, doc -> translateProse(at, doc) }

/** 登记处那一行的 `machineBlocks`：机器页一行「译成」（摆不摆由机器页照那台开没开判）。 */
val langBlock: MachineBlock = { LangRow(it) }

/** 顶栏那一颗「译」：开着高亮；点了 `translate-set`。这一处也收这条会话的 `translate` 主题与行上的格，又接上那台时带看着的块重问。 */
@Composable
private fun TranslateHead(head: ChatHead) {
    val phone = LocalTranslatePhone.current ?: return
    val features by head.features.collectAsState()
    if (!featureOn(features, FEATURE)) return
    val at = remember(head.host, head.sid) { TranslateSid(head.host, head.sid) }
    // 这条会话的屏关了 · 那台关了 translate ⇒ 排着的那一问撤掉、手上那一份不留。
    DisposableEffect(at) { onDispose { phone.drop(at) } }
    LaunchedEffect(head) {
        launch { head.cells.collect { phone.rows(at, head.link, it) } }
        launch { head.link.seen.collect { phone.resync(at, head.link) } }
        head.link.changed
            .filterIsInstance<Changed.Translate>()
            .collect { c -> if (c.key == head.sid) phone.changed(at, head.link, c.body) }
    }
    val on by phone.on(at, head.link)
    val tokens = LocalAppTokens.current
    val label = copyText("translate.head.toggle")
    val tip = copyText("translate.head.toggleTip")
    Box(
        Modifier
            .padding(horizontal = 4.dp)
            .size(36.dp)
            .background(if (on == true) tokens.selectedBg else Color.Transparent, RoundedCornerShape(tokens.radius.m))
            .clickable(role = Role.Button) { phone.toggle(at, head.link) }
            .semantics {
                contentDescription = tip
                selected = on == true
            }.testTag(HEAD_TAG),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            label,
            style = MaterialTheme.typography.titleMedium,
            color = if (on == true) tokens.accent else MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

/** 正文格口：这一块照它此刻的格排（[compose]）、块尾放按钮或那一句；那台没开 translate · 这条会话「译」关着 ⇒ 不交（原树）。 */
@Composable
private fun translateProse(
    at: ProseAt,
    doc: Doc,
): ProseShow? {
    val phone = LocalTranslatePhone.current ?: return null
    val features by at.head.features.collectAsState()
    if (!featureOn(features, FEATURE)) return null
    val sid = remember(at.head.host, at.head.sid) { TranslateSid(at.head.host, at.head.sid) }
    val segs = segCount(doc)
    // 进了列表的组合 ＝ 看得到它（LazyColumn 只组合屏上的那几项）：记进看着的，离开删。
    val block = remember(sid, at.record, at.block, segs) { phone.block(sid, at.head.link, at.record, at.block, segs) }
    DisposableEffect(block) {
        phone.seen(sid, block)
        onDispose { phone.gone(sid, block) }
    }
    val v by block.view
    if (!v.on) return null
    val c = remember(doc, v) { compose(doc, { v.states.getOrNull(it) }, v.original) }
    val tail: (@Composable () -> Unit)? =
        when {
            c.ready -> {
                { BlockToggle(v.original) { phone.flip(sid, block) } }
            }
            c.note != null -> {
                { BlockNote(c.note, c.warn) }
            }
            else -> null
        }
    return ProseShow(c.doc, tail)
}

/** 块尾那一颗：看着译文 ⇒「看原文」，看着原文 ⇒「看译文」。 */
@Composable
private fun BlockToggle(
    original: Boolean,
    onClick: () -> Unit,
) {
    Row(Modifier.fillMaxWidth()) {
        SecondaryButton(onClick = onClick, modifier = Modifier.testTag(TOGGLE_TAG)) {
            Text(if (original) copyText("translate.cell.translated") else copyText("translate.cell.original"), style = monoSmall)
        }
    }
}

/** 块尾那一句（后端写好的：在译 · 没译成 · 原因）；没译成 ⇒ 警示色。 */
@Composable
private fun BlockNote(
    note: String,
    warn: Boolean,
) {
    val tokens = LocalAppTokens.current
    Text(
        note,
        style = monoSmall,
        color = if (warn) tokens.warn else tokens.textFaint,
        modifier = Modifier.padding(vertical = tokens.spacing.xs).testTag(NOTE_TAG),
    )
}

/** 机器页那一行「译成」＋ 下拉：值住那台（`translate-lang-read` · `translate-lang-set`），选项过码、标签是后端写好的。问没成 ⇒ 灰着。 */
@Composable
private fun LangRow(at: MachineRowAt) {
    val scope = rememberCoroutineScope()
    var langs by remember(at.host) { mutableStateOf<TranslateLangs?>(null) }
    var open by remember { mutableStateOf(false) }
    // 每接上那台一回读一次（离线时打开的，网回来照读）；没读成 ⇒ 照旧灰着。
    LaunchedEffect(at.host, at.link) {
        at.link.seen.collect {
            RealTranslateIo.langRead(at.link)?.let { got -> langs = got }
        }
    }
    val tokens = LocalAppTokens.current
    val l = langs
    Row(Modifier.fillMaxWidth().heightIn(min = 56.dp).testTag(LANG_TAG), verticalAlignment = Alignment.CenterVertically) {
        Text(copyText("translate.settings.lang"), style = MaterialTheme.typography.bodyLarge, modifier = Modifier.weight(1f))
        Box {
            SecondaryButton(onClick = { open = true }, enabled = l != null) {
                Text(
                    l
                        ?.choices
                        ?.firstOrNull { it.lang == l.lang }
                        ?.label
                        .orEmpty(),
                    color = if (l == null) tokens.textFaint else Color.Unspecified,
                )
                PhIcon(Ph.CaretDown, null, size = 16.dp)
            }
            DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
                l?.choices?.forEach { c ->
                    DropdownMenuItem(text = { Text(c.label) }, onClick = {
                        open = false
                        scope.launch {
                            RealTranslateIo.langSet(at.link, c.lang)?.let { got -> langs = got }
                        }
                    })
                }
            }
        }
    }
}

private const val FEATURE = "translate"

/** 判据 · 截图台架认的那几个标。 */
const val HEAD_TAG = "translate-head"
const val TOGGLE_TAG = "translate-toggle"
const val NOTE_TAG = "translate-note"
const val LANG_TAG = "translate-lang"
