package com.ccmonitor.mobile.ui.accounts.rotation

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.ccmonitor.mobile.core.copy.copyText
import com.ccmonitor.mobile.core.ui.button.SecondaryButton
import com.ccmonitor.mobile.core.ui.icon.Ph
import com.ccmonitor.mobile.core.ui.icon.PhIcon
import com.ccmonitor.mobile.core.ui.theme.Touch
import com.ccmonitor.mobile.core.wire.gen.RotAccount
import com.ccmonitor.mobile.core.wire.gen.RotEdit
import com.ccmonitor.mobile.core.wire.gen.RotEditAddValue
import com.ccmonitor.mobile.core.wire.gen.RotEditPruneValue
import com.ccmonitor.mobile.core.wire.gen.RotEditRemoveValue
import com.ccmonitor.mobile.core.wire.gen.RotMark
import com.ccmonitor.mobile.core.wire.gen.RotMeter
import com.ccmonitor.mobile.core.wire.gen.RotRow
import com.ccmonitor.mobile.core.wire.gen.RotationViewReply
import com.ccmonitor.mobile.ui.common.AccountBadge
import com.ccmonitor.mobile.ui.common.PickRow
import com.ccmonitor.mobile.ui.common.SheetHead

/** 号牌这一块：小标题 ＋ 号牌（390 宽一排三个、360 宽一排两个）＋ 末尾「＋ 加号」＋ 点开的那个号。 */
@Composable
internal fun Cards(
    ui: RotationUi,
    view: RotationViewReply,
    board: RotationBoard,
) {
    RotHeader(copyText("rot.h.cards"), copyText("rot.h.cardsHint"))
    val listed = view.accounts.take(view.listed.toInt())
    val rects = remember { mutableStateMapOf<Int, Rect>() }
    var drag by remember { mutableStateOf<Pair<Int, Offset>?>(null) }
    var adding by remember { mutableStateOf(false) }
    val haptic = LocalHapticFeedback.current
    val target = drag?.let { (_, at) -> rects.entries.firstOrNull { it.value.contains(at) }?.key }
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val cols = if (maxWidth >= WIDE) 3 else 2
        val w = (maxWidth - GAP * (cols - 1)) / cols
        FlowRow(horizontalArrangement = Arrangement.spacedBy(GAP), verticalArrangement = Arrangement.spacedBy(GAP)) {
            listed.forEachIndexed { i, f ->
                Card(
                    i = i,
                    f = f,
                    row = rowOf(view, f.account),
                    ui = ui,
                    board = board,
                    lifted = drag?.first == i,
                    landing = target == i && drag?.first != i,
                    modifier =
                        Modifier
                            .width(w)
                            .onGloballyPositioned { rects[i] = it.boundsInRoot() }
                            .cardDrag(i, rects, onMove = { d ->
                                if (drag == null && d != null) haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                                drag = d
                            }) { from, at ->
                                drag = null
                                val to = rects.entries.firstOrNull { it.value.contains(at) }?.key ?: return@cardDrag
                                cardMove(view, listed, from, to)?.let { board.edit(it) }
                            },
                )
            }
            AddCard(Modifier.width(w), enabled = view.accounts.size > view.listed) { adding = true }
        }
    }
    pruneEdit(view)?.let { e ->
        SecondaryButton(onClick = { board.edit(e) }, modifier = Modifier.testTag("rot-prune")) { Text(copyText("rot.acct.prune")) }
    }
    ui.open?.let { a -> EditSheet(ui, view, board, a) }
    if (adding) AddSheet(view, board) { adding = false }
}

/** 「清掉库里没有的号」那一发（同桌面）：号列表里有那台标了 `missing` 的号才有。 */
internal fun pruneEdit(view: RotationViewReply): RotEdit? = if (view.board.rows.any { it.missing == true }) RotEdit.Prune(RotEditPruneValue) else null

/** 长按（先震一下）再拖：拖的时候号牌浮起；松在哪张号牌上 ⇒ 排到它前头。 */
private fun Modifier.cardDrag(
    i: Int,
    rects: Map<Int, Rect>,
    onMove: (Pair<Int, Offset>?) -> Unit,
    onDrop: (Int, Offset) -> Unit,
): Modifier =
    pointerInput(i) {
        var at = Offset.Zero
        detectDragGesturesAfterLongPress(
            onDragStart = { off ->
                at = (rects[i]?.topLeft ?: Offset.Zero) + off
                onMove(i to at)
            },
            onDrag = { ch, d ->
                ch.consume()
                at += d
                onMove(i to at)
            },
            onDragEnd = { onDrop(i, at) },
            onDragCancel = { onMove(null) },
        )
    }

@Composable
private fun Card(
    i: Int,
    f: RotAccount,
    row: RotRow?,
    ui: RotationUi,
    board: RotationBoard,
    lifted: Boolean,
    landing: Boolean,
    modifier: Modifier,
) {
    val accent = MaterialTheme.colorScheme.primary
    val open = ui.open == f.account
    val marks = row?.marks.orEmpty()
    val dashed = marks.any { it.dashed }
    val border =
        when {
            open || landing -> BorderStroke(if (landing) 2.dp else 1.dp, accent)
            dashed -> null
            else -> BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant)
        }
    Box(modifier.graphicsLayer { shadowElevation = if (lifted) LIFT else 0f }) {
        Surface(
            shape = RoundedCornerShape(6.dp),
            color = MaterialTheme.colorScheme.surfaceContainer,
            border = border,
            modifier =
                Modifier
                    .fillMaxWidth()
                    .height(44.dp)
                    .dashedFrame(dashed && border == null, MaterialTheme.colorScheme.outline)
                    .clickable { board.open(if (open) null else f.account) }
                    .semantics { contentDescription = (listOf(board.label(f.account)) + marks.map { it.tip } + listOfNotNull(row?.hover)).joinToString(copyText("kit.text.sep")) }
                    .testTag("${RotTags.CARD}-${f.account}"),
        ) {
            Row(Modifier.padding(horizontal = 8.dp).dim(f.blocked != null), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Text((i + 1).toString(), style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                AccountBadge(f.plate.text, f.plate.color, 18)
                NameWithMarks(board.label(f.account), marks, Modifier.weight(1f))
                Meters(f)
            }
        }
    }
}

/** 号牌上的小计量：这号有几窗画几条（照窗长从短到长）；窗名 · 画不画满照那台给的（`meters`）。 */
@Composable
internal fun Meters(f: RotAccount) {
    Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
        for (m in f.meters) Meter(m)
    }
}

@Composable
private fun Meter(m: RotMeter) {
    val track = MaterialTheme.colorScheme.outlineVariant
    val fill = if (m.full) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurface
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(3.dp)) {
        Text(m.label, style = MaterialTheme.typography.labelSmall.copy(fontSize = MaterialTheme.typography.labelSmall.fontSize * 0.75f), color = MaterialTheme.colorScheme.onSurfaceVariant)
        Box(Modifier.width(18.dp).height(3.dp).background(track, RoundedCornerShape(2.dp))) {
            Box(Modifier.fillMaxWidth((m.used / PCT).coerceIn(0.0, 1.0).toFloat()).height(3.dp).background(fill, RoundedCornerShape(2.dp)))
        }
    }
}

@Composable
private fun AddCard(
    modifier: Modifier,
    enabled: Boolean,
    onClick: () -> Unit,
) {
    Box(
        modifier
            .height(44.dp)
            .border(1.dp, MaterialTheme.colorScheme.outlineVariant, RoundedCornerShape(6.dp))
            .clickable(enabled = enabled, onClick = onClick)
            .dim(!enabled),
        contentAlignment = Alignment.Center,
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            PhIcon(Ph.Plus, contentDescription = null, size = Touch.iconInline, tint = MaterialTheme.colorScheme.onSurfaceVariant)
            Text(copyText("rot.card.add"), color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}

/** 「＋ 加号」：号列表外的那几个（那台给的，`accounts` 里 `listed` 之后的）。 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun AddSheet(
    view: RotationViewReply,
    board: RotationBoard,
    onDismiss: () -> Unit,
) {
    ModalBottomSheet(onDismissRequest = onDismiss) {
        SheetHead(copyText("rot.card.add"), null)
        view.accounts.drop(view.listed.toInt()).forEach { f ->
            PickRow(board.label(f.account), "rot-add-${f.account}", onClick = {
                onDismiss()
                board.edit(RotEdit.Add(RotEditAddValue(f.account)))
            }, lead = { AccountBadge(f.plate.text, f.plate.color, 20) })
        }
        SheetEnd()
    }
}

/** 号名旁的记号（那台照声明给的字形；虚线框画在号牌 · 那一行上）。 */
@Composable
internal fun Marks(marks: List<RotMark>) {
    marks.mapNotNull { it.glyph }.forEach { g -> Text(g, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant) }
}

/** 号名（长的截断）＋ 紧跟着的记号。 */
@Composable
internal fun NameWithMarks(
    name: String,
    marks: List<RotMark>,
    modifier: Modifier = Modifier,
    bold: Boolean = false,
) {
    Row(modifier, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(3.dp)) {
        Text(
            name,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            style = MaterialTheme.typography.bodyMedium,
            fontWeight = if (bold) FontWeight.SemiBold else null,
            modifier = Modifier.weight(1f, fill = false),
        )
        Marks(marks)
    }
}

/** 延迟切入那种记号：号牌 · 那一行画虚线框（字从悬停那一句读）。 */
internal fun Modifier.dashedFrame(
    on: Boolean,
    line: Color,
): Modifier =
    if (!on) {
        this
    } else {
        drawBehind {
            drawRoundRect(
                line,
                style = Stroke(1.dp.toPx(), pathEffect = PathEffect.dashPathEffect(floatArrayOf(6f, 4f))),
                cornerRadius = CornerRadius(6.dp.toPx()),
            )
        }
    }

/**
 * 设置页点号牌从底下拉出的编辑小窗（同桌面 `accountPane`）：头一行号名 · 用量与重置 · ✕；那台给的格（挂着的缩进）；
 * 底行「改的是策略「X」 · 改一格就存成新版」接在用旧版那一句［都载入新版］·［移出这份策略］。
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun EditSheet(
    ui: RotationUi,
    view: RotationViewReply,
    board: RotationBoard,
    account: String,
) {
    val row = rowOf(view, account) ?: return
    val f = view.accounts.firstOrNull { it.account == account } ?: return
    val muted = MaterialTheme.colorScheme.onSurfaceVariant
    ModalBottomSheet(onDismissRequest = { board.open(null) }, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true), modifier = Modifier.testTag("rot-pane-$account")) {
        Column(Modifier.padding(horizontal = 20.dp).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                AccountBadge(f.plate.text, f.plate.color, 20)
                Text(board.label(account), fontWeight = FontWeight.SemiBold)
                Marks(row.marks)
                Text(row.line, style = MaterialTheme.typography.bodySmall, color = muted, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                IconButton(onClick = { board.open(null) }, modifier = Modifier.semantics { contentDescription = copyText("kit.drawer.close") }) {
                    PhIcon(Ph.X, contentDescription = null, size = Touch.iconInline, tint = muted)
                }
            }
            f.blocked?.let { b -> NoteBox(NoteTone.WARN) { Text(b.text, style = MaterialTheme.typography.bodySmall) } }
            paneCells(row).forEach { (cell, indent) -> CellRows(ui, board, cell, row.row.toInt(), indent) }
            HorizontalDivider()
            val (foot, older) = paneFoot(view)
            Text(foot, style = MaterialTheme.typography.bodySmall, color = muted)
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End)) {
                if (older) OutlinedButton(onClick = board::loadNew) { Text(copyText("rot.hint.loadAll")) }
                SecondaryButton(onClick = {
                    board.open(null)
                    board.edit(RotEdit.Remove(RotEditRemoveValue(row.row)))
                }) { Text(copyText("rot.acct.remove")) }
            }
        }
        SheetEnd()
    }
}

private val WIDE = 340.dp
private val GAP = 8.dp
private const val PCT = 100.0
private const val LIFT = 12f
