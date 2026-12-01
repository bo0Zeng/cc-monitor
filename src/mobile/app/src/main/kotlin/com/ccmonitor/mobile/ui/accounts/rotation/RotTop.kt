package com.ccmonitor.mobile.ui.accounts.rotation

import android.net.Uri
import android.provider.OpenableColumns
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.ccmonitor.mobile.core.copy.copyText
import com.ccmonitor.mobile.core.ui.button.SecondaryButton
import com.ccmonitor.mobile.core.wire.gen.RotHint
import com.ccmonitor.mobile.core.wire.gen.RotHintDo
import com.ccmonitor.mobile.core.wire.gen.RotNote
import com.ccmonitor.mobile.core.wire.gen.RotStrategyItem
import com.ccmonitor.mobile.core.wire.gen.RotationViewReply
import com.ccmonitor.mobile.core.wire.gen.Tone
import com.ccmonitor.mobile.ui.common.CopyDetailButton
import com.ccmonitor.mobile.ui.common.PickRow
import com.ccmonitor.mobile.ui.common.SheetHead

// ─────────────────────────────── 第一行

/**
 * 设置页策略一行：下拉看哪份（满宽 48 dp；编辑 · 模拟照它）＋ 右边「⋯」（对策略的操作只在设置页）＋ 下面的说明（默认两行，点 ⌄ 展开）。
 * 这台用哪份在上面「本机用」那一行（[PlanRow]）；会话那一块不选策略。
 */
@Composable
internal fun FirstRow(
    ui: RotationUi,
    board: RotationBoard,
) {
    var picking by remember { mutableStateOf(false) }
    var more by remember { mutableStateOf(false) }
    val list = ui.list?.strategies.orEmpty()
    val current =
        ui.view
            ?.strategy
            ?.id
            .orEmpty()
    val item = list.firstOrNull { it.id == current }
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        PickField(item?.id ?: copyText("rot.none.label"), Modifier.weight(1f).testTag(RotTags.PICK)) { picking = true }
        Surface(onClick = { more = true }, shape = RoundedCornerShape(6.dp), color = MaterialTheme.colorScheme.surface, modifier = Modifier.size(48.dp).testTag(RotTags.MORE)) {
            Row(horizontalArrangement = Arrangement.Center, verticalAlignment = Alignment.CenterVertically) { Text(MORE_GLYPH, style = MaterialTheme.typography.titleMedium) }
        }
    }
    About(ui.view, board)
    if (picking) {
        PickSheet(list, current, title = copyText("rot.top.pick"), none = false, settings = true, board = board, onPick = { id ->
            picking = false
            if (id != current.ifEmpty { null }) board.pick(id)
        }) { picking = false }
    }
    if (more) MoreSheet(item, board) { more = false }
}

/** 下拉那一格（满宽 48 dp）：选中的那一份的名字 ＋ ⌄；点开抽屉。 */
@Composable
internal fun PickField(
    text: String,
    modifier: Modifier = Modifier,
    onClick: () -> Unit,
) {
    Surface(
        onClick = onClick,
        shape = RoundedCornerShape(6.dp),
        color = MaterialTheme.colorScheme.surfaceContainer,
        border = BorderStroke(1.dp, MaterialTheme.colorScheme.outline),
        modifier = modifier.heightIn(min = 48.dp),
    ) {
        Row(Modifier.padding(horizontal = 12.dp, vertical = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(text, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
            Text(CARET, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}

/** 说明：选中那份的开头注释（默认两行，⌄ 展开）；这台不轮换、也没在看哪份 ⇒ 那一句 ＋［新建策略…］。 */
@Composable
private fun About(
    view: RotationViewReply?,
    board: RotationBoard,
) {
    val muted = MaterialTheme.colorScheme.onSurfaceVariant
    val st = view?.strategy
    if (st == null) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            Text(copyText("rot.none.desc"), color = muted, style = MaterialTheme.typography.bodyMedium)
            SecondaryButton(onClick = board::create) { Text(copyText("rot.more.create")) }
        }
        return
    }
    if (st.description.isBlank()) return
    var open by rememberSaveable(st.id) { mutableStateOf(false) }
    Column(Modifier.fillMaxWidth().combinedClickableOnce { open = !open }) {
        Text(
            st.description
                .split("\n\n")
                .filter(String::isNotBlank)
                .joinToString("\n\n"),
            style = MaterialTheme.typography.bodyMedium,
            color = muted,
            maxLines = if (open) Int.MAX_VALUE else 2,
            overflow = TextOverflow.Ellipsis,
        )
        if (!open) Text(CARET, color = muted)
    }
}

@OptIn(ExperimentalFoundationApi::class)
private fun Modifier.combinedClickableOnce(onClick: () -> Unit): Modifier = this.combinedClickable(onClick = onClick)

/** 下拉抽屉：每份（文件名 · 说明第一行；出错的写「这份策略出错」；带「本机用」「手写」小标）；选中的打勾；[none] ⇒ 头一行「不轮换」；[settings] ⇒ 末尾「新建策略…」。 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun PickSheet(
    list: List<RotStrategyItem>,
    current: String,
    title: String,
    none: Boolean,
    settings: Boolean,
    board: RotationBoard,
    onPick: (String?) -> Unit,
    onDismiss: () -> Unit,
) {
    ModalBottomSheet(onDismissRequest = onDismiss) {
        SheetHead(title, null)
        if (none) {
            PickRow(
                copyText("rot.none.label"),
                "rot-pick-none",
                second = copyText("rot.none.desc"),
                selected = current.isEmpty(),
                onClick = { onPick(null) },
            )
        }
        list.forEach { st ->
            PickRow(
                st.id,
                "rot-pick-${st.id}",
                second = if (st.error != null) copyText("rot.top.unreadable") else st.summary.ifEmpty { null },
                selected = st.id == current,
                onClick = { onPick(st.id) },
                trail = {
                    if (st.plan) Tag(copyText("rot.plan.label"))
                    if (st.hand) Tag(copyText("rot.tag.hand"))
                },
            )
        }
        if (settings) {
            HorizontalDivider(Modifier.padding(vertical = 4.dp))
            PickRow(copyText("rot.more.create"), "rot-pick-create", onClick = {
                onDismiss()
                board.create()
            })
        }
        SheetEnd()
    }
}

/**
 * 「⋯」抽屉（设置页）：复制 · 改名… · 删除（那台说删不得 ⇒ 灰，右边那台写的为什么，长按列出那台写好的在用会话）·
 * 新建策略… · 从文件添加…。
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun MoreSheet(
    item: RotStrategyItem?,
    board: RotationBoard,
    onDismiss: () -> Unit,
) {
    val context = LocalContext.current
    val pickFile =
        rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
            onDismiss()
            uri?.let { readPicked(context, it) }?.let { (name, text) -> board.add(name, text) }
        }
    var users by remember { mutableStateOf(false) }
    // 点一行：先收起抽屉，再做那一件。
    val then = { go: () -> Unit ->
        onDismiss()
        go()
    }
    ModalBottomSheet(onDismissRequest = onDismiss) {
        item?.let { st ->
            SheetHead(st.id, null)
            PickRow(copyText("render.codeBlock.copy"), "rot-more-copy", onClick = { then { board.copy(st.id) } })
            PickRow(copyText("rot.more.rename"), "rot-more-rename", onClick = { then { board.rename(st.id, st.rev) } })
            // 能不能删 · 为什么 · 谁在用都是那台判好写好的（与删命令拒的同一处）。
            val rm = st.remove
            PickRow(
                copyText("rsFilewinWriteops.label.delete"),
                "rot-more-delete",
                enabled = rm.enabled,
                onClick = { if (rm.enabled) then { board.remove(st.id) } },
                onLongClick = { if (rm.who != null) users = !users },
                trail = { rm.why?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant) } },
            )
            val who = rm.who
            if (users && who != null) {
                Text(
                    who,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(horizontal = 20.dp),
                )
            }
            HorizontalDivider(Modifier.padding(vertical = 4.dp))
        }
        PickRow(copyText("rot.more.create"), "rot-more-create", onClick = { then { board.create() } })
        PickRow(copyText("rot.more.add"), "rot-more-add", onClick = { pickFile.launch(arrayOf("*/*")) })
        SheetEnd()
    }
}

/** 从手机上选的那一份读成（名字，原文）；读不了 ⇒ `null`。 */
private fun readPicked(
    context: android.content.Context,
    uri: Uri,
): Pair<String, String>? =
    runCatching {
        val name =
            context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c -> if (c.moveToFirst()) c.getString(0) else null }
        val text = context.contentResolver.openInputStream(uri)?.use { it.readBytes().decodeToString() } ?: return null
        (name ?: uri.lastPathSegment.orEmpty()) to text
    }.getOrNull()

@Composable
internal fun Tag(text: String) {
    Surface(shape = RoundedCornerShape(4.dp), border = BorderStroke(1.dp, MaterialTheme.colorScheme.primary), color = MaterialTheme.colorScheme.surface) {
        Text(text, style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.primary, modifier = Modifier.padding(horizontal = 6.dp, vertical = 1.dp))
    }
}

@Composable
internal fun SheetEnd() {
    Row(Modifier.navigationBarsPadding().padding(bottom = 12.dp)) {}
}

// ─────────────────────────────── 提示

/** 提示：一条一块，字是那台写好的；颜色与按钮照 `hint.k`（同桌面那张表）。手机没有悬停：设时区直接把「设成 {zone}」写在按钮上。 */
@Composable
internal fun Hints(
    ui: RotationUi,
    view: RotationViewReply,
    board: RotationBoard,
    onOpenFile: (String) -> Unit,
) {
    view.hints.forEach { n -> Hint(n, ui, board, onOpenFile) }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun Hint(
    n: RotNote,
    ui: RotationUi,
    board: RotationBoard,
    onOpenFile: (String) -> Unit,
) {
    val h = n.hint
    NoteBox(toneOf(n.tone), Modifier.testTag("rot-hint-${h.k}")) {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            if (n.tone == Tone.NEED) NeedsTag()
            Text(n.text, style = MaterialTheme.typography.bodyMedium)
        }
        FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End)) {
            // 那台给齐的那几颗（字写好）照抄、照 `does` 接线。
            n.acts.orEmpty().forEach { a ->
                val d = a.does
                OutlinedButton(
                    onClick = {
                        when (d) {
                            is RotHintDo.Code -> onOpenFile(d.path)
                            RotHintDo.Rewrite -> board.rewrite(a.label)
                        }
                    },
                    modifier = Modifier.testTag("rot-act-${d.k}"),
                ) { Text(a.label) }
            }
            when (h) {
                is RotHint.StrategyError -> CopyDetailButton(n.text, n.detail)
                is RotHint.TzUnknown -> OutlinedButton(onClick = { board.setTz(h.zone) }) { Text(copyText("rot.hint.setTzTip", "zone" to h.zone)) }
                RotHint.Newer -> OutlinedButton(onClick = board::loadNew) { Text(copyText("rot.hint.loadNew")) }
                is RotHint.Older -> OutlinedButton(onClick = board::loadNew) { Text(copyText("rot.hint.loadAll")) }
                is RotHint.OldScripts -> OutlinedButton(onClick = board::toggleOld) { Text(copyText("rot.hint.which")) }
                else -> Unit
            }
        }
    }
    if (h is RotHint.OldScripts && ui.oldOpen) {
        ModalBottomSheet(onDismissRequest = board::toggleOld) {
            SheetHead(copyText("rot.hint.which"), null)
            h.files.forEach { f ->
                PickRow(f.name, "rot-old-${f.name}", second = f.path, mono = true, onClick = {
                    board.toggleOld()
                    onOpenFile(f.path)
                })
            }
            SheetEnd()
        }
    }
}

@Composable
private fun NeedsTag() {
    val ink = toneInk(NoteTone.WARN)
    Surface(shape = RoundedCornerShape(4.dp), border = BorderStroke(1.dp, ink), color = MaterialTheme.colorScheme.surface) {
        Text(copyText("beSession.needs.unknown"), style = MaterialTheme.typography.labelSmall, color = ink, modifier = Modifier.padding(horizontal = 6.dp, vertical = 1.dp))
    }
}

// ─────────────────────────────── 确认 · 名字

/** 等人点头的那一件：删除策略（撤不回，默认焦点［取消］）· 问名字。 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun RotAsks(
    ui: RotationUi,
    board: RotationBoard,
) {
    when (val ask = ui.ask) {
        null -> Unit
        is RotAsk.Delete -> Confirm(copyText("rot.ask.deleteTitle", "name" to ask.id), copyText("rot.ask.deleteBody"), copyText("rsFilewinWriteops.label.delete"), board)
        is RotAsk.Name -> AskName(ask, board)
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun Confirm(
    title: String,
    body: String,
    go: String,
    board: RotationBoard,
) {
    val cancel = remember { FocusRequester() }
    ModalBottomSheet(onDismissRequest = { board.answer(false) }, modifier = Modifier.testTag("rot-confirm")) {
        Column(Modifier.padding(horizontal = 20.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Text(title, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
            Text(body, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End)) {
                OutlinedButton(onClick = { board.answer(false) }, modifier = Modifier.focusRequester(cancel)) { Text(copyText("kit.dialog.cancel")) }
                Button(onClick = { board.answer(true) }) { Text(go) }
            }
        }
        SheetEnd()
    }
    LaunchedEffect(Unit) { runCatching { cancel.requestFocus() } }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun AskName(
    ask: RotAsk.Name,
    board: RotationBoard,
) {
    var name by remember(ask) { mutableStateOf(ask.initial) }
    ModalBottomSheet(onDismissRequest = { board.named("") }, modifier = Modifier.testTag("rot-ask-name")) {
        Column(Modifier.padding(horizontal = 20.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Text(ask.title, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
            OutlinedTextField(name, { name = it }, label = { Text(ask.label) }, singleLine = true, modifier = Modifier.fillMaxWidth())
            ask.note?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant) }
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End)) {
                SecondaryButton(onClick = { board.named("") }) { Text(copyText("kit.dialog.cancel")) }
                Button(onClick = { board.named(name) }, enabled = name.isNotBlank()) { Text(ask.action) }
            }
        }
        SheetEnd()
    }
}

internal const val CARET = "⌄"
private const val MORE_GLYPH = "⋯"

/** 变淡（事实上用不了的号牌 · 灰掉的那一项）。 */
internal fun Modifier.dim(on: Boolean): Modifier = alpha(if (on) DIM else 1f)

private const val DIM = 0.45f
