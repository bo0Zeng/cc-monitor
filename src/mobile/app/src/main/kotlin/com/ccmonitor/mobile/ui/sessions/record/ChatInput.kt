package com.ccmonitor.mobile.ui.sessions.record

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.AssistChip
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledIconButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEvent
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.isAltPressed
import androidx.compose.ui.input.key.isCtrlPressed
import androidx.compose.ui.input.key.isMetaPressed
import androidx.compose.ui.input.key.isShiftPressed
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntRect
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Popup
import androidx.compose.ui.window.PopupPositionProvider
import androidx.compose.ui.window.PopupProperties
import com.ccmonitor.mobile.core.copy.copyText
import com.ccmonitor.mobile.core.ui.Glyphs
import com.ccmonitor.mobile.core.ui.button.SecondaryButton
import com.ccmonitor.mobile.core.ui.icon.Ph
import com.ccmonitor.mobile.core.ui.icon.PhIcon
import com.ccmonitor.mobile.core.ui.theme.LocalAppTokens
import com.ccmonitor.mobile.core.ui.theme.Touch
import com.ccmonitor.mobile.core.wire.gen.AgentPick
import com.ccmonitor.mobile.core.wire.gen.CanSay
import com.ccmonitor.mobile.core.wire.gen.ComposeEnter
import com.ccmonitor.mobile.core.wire.gen.ComposeHint
import com.ccmonitor.mobile.core.wire.gen.ComposeRow
import com.ccmonitor.mobile.core.wire.gen.SessionAct
import com.ccmonitor.mobile.core.wire.gen.SessionCan
import com.ccmonitor.mobile.core.wire.gen.SessionCommand
import com.ccmonitor.mobile.core.wire.gen.SessionCommands
import com.ccmonitor.mobile.core.wire.gen.ShellMode
import com.ccmonitor.mobile.core.wire.gen.TurnRow
import com.ccmonitor.mobile.ui.sessions.record.attach.AttachActions
import com.ccmonitor.mobile.ui.sessions.record.attach.AttachArea
import com.ccmonitor.mobile.ui.sessions.record.attach.AttachSource
import com.ccmonitor.mobile.ui.sessions.record.attach.AttachUi
import com.ccmonitor.mobile.ui.sessions.record.attach.PlusAttachRow
import com.ccmonitor.mobile.ui.sessions.record.attach.rememberAttachPick
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch

/** 输入那一圈要的几样动作（聊天屏往会话里做的事都经 [ChatSession]）。 */
data class ChatInputActions(
    val send: (String) -> Unit = {},
    val stop: () -> Unit = {},
    /** 换模型；第二个是选的推理档原值（那个模型没档 ⇒ `null`）。 */
    val switchModel: (AgentPick, String?) -> Unit = { _, _ -> },
    val switchPermission: (AgentPick) -> Unit = {},
    val loadPicks: () -> Unit = {},
    val loadCommands: () -> Unit = {},
    val say: (String) -> Unit = {},
    /** 撤待发里还没回执的一句（按编号）。 */
    val withdraw: (String) -> Unit = {},
    /** 撤输入队名单里一条（按编号，哪一端投的都行）。 */
    val cancelQueued: (String) -> Unit = {},
    /** 输入框里的字变了（本地存草稿）。 */
    val editDraft: (String) -> Unit = {},
    /** 输入框上方那一排附件；这条会话没有那一排（新建会话）⇒ `null`。 */
    val attach: AttachActions? = null,
    /** 流里自己那句的长按与就地编辑（[SaidEdit]）；新建会话还没起成 ⇒ `null`（没有可编辑的）。 */
    val said: SaidActions? = null,
    /** 字或光标变了：问那台 `compose-hint`（[ComposeHints]）。 */
    val hint: suspend (text: String, cursor: Int, fresh: Boolean) -> HintGot = { _, _, _ -> HintGot.Ok(ComposeHint(open = false, rows = emptyList(), said = null)) },
    /** ↑ 翻自己发过的：那台那几轮（[SaidFlip]）。 */
    val turns: () -> List<TurnRow> = { emptyList() },
    /** 那一轮开头那一句的原文；不是人说的 · 取不回 ⇒ `null`。 */
    val saidText: suspend (TurnRow) -> String? = { null },
)

/** 问一次 `compose-hint` 的结局：那台的回包 · 问不成时那一句。 */
sealed interface HintGot {
    data class Ok(
        val hint: ComposeHint,
    ) : HintGot

    data class Failed(
        val said: String,
    ) : HintGot
}

/**
 * 输入框上方那张 `/` 补全列表此刻画什么。判法全在那台 `compose-hint`（出不出 · 哪几行 · 填什么 · Enter 做什么），这里只记回包、只认最后一问
 * （同电脑端 `compose-complete.ts`）：列表没开着那一问带 `fresh`（那台重拉一次命令表）；没开着时问不成不出列表（多半只是打字），开着时写那一句。
 */
internal class ComposeHints(
    private val ask: suspend (text: String, cursor: Int, fresh: Boolean) -> HintGot,
) {
    var shown by mutableStateOf(false)
        private set

    /**
     * 此刻在 shell 模式里（那台回包的 `shell`，同电脑端 `composer.ts`）；不在 ⇒ `null`。按会话各一份（`remember(sid)`），切会话就是新的一份。
     * 模式里问的字是「前缀 ＋ 框里的字」、不带 `fresh`；出模式：回包不带 · 框空退格（[backspace]）· 交出去（[handOff]）· 翻看前（[leave]）。
     */
    var shell by mutableStateOf<ShellMode?>(null)
        private set
    var rows by mutableStateOf<List<ComposeRow>>(emptyList())
        private set

    /** 没有行时那一句（无匹配 · 那台那一句）。 */
    var said by mutableStateOf<String?>(null)
        private set
    var sel by mutableIntStateOf(0)
        private set
    private var asked = 0

    /**
     * 字或光标变了：问一次。回 shell 模式进出时框里要换成的字（进 ⇒ 拿掉开头那个前缀；回包不带、此刻在模式里 ⇒ 前缀放回去）；不用换 ⇒ `null`。
     * [now] 是回包回来时框里的字（这一问之后又改过 ⇒ 照改过的换；已不以前缀开头 ⇒ 不进）。
     */
    suspend fun update(
        text: String,
        cursor: Int,
        now: () -> String = { text },
    ): String? {
        val lead = shell?.prefix.orEmpty()
        val n = ++asked
        when (val got = ask(lead + text, cursor + lead.length, lead.isEmpty() && !shown)) {
            is HintGot.Failed ->
                if (n == asked && shown) {
                    rows = emptyList()
                    said = got.said
                }
            is HintGot.Ok -> {
                if (n != asked) return null
                val h = got.hint
                val turn = shellTurn(h.shell, now())
                if (!h.open) {
                    close()
                    return turn
                }
                val kept = rows.getOrNull(sel)?.name
                rows = h.rows
                said = h.said
                sel = maxOf(0, h.rows.indexOfFirst { it.name == kept })
                shown = true
                return turn
            }
        }
        return null
    }

    /** 回包的 `shell` 对上此刻框里的字：进 · 出模式，回框里要换成的字。 */
    private fun shellTurn(
        got: ShellMode?,
        box: String,
    ): String? {
        val was = shell
        val (next, text) =
            when {
                // 回包不带、此刻在模式里 ⇒ 出模式、前缀放回框里。
                got == null -> null to was?.let { said(box) }
                // 已在模式里 ⇒ 照新的那一份（字不动）。
                was != null -> got to null
                // 进模式 ⇒ 拿掉框里开头那个前缀；框里的字已不以它开头 ⇒ 不进。
                box.startsWith(got.prefix) -> got to box.removePrefix(got.prefix)
                else -> null to null
            }
        shell = next
        return text
    }

    /** 框里的字交出去会是的那一句（存草稿 · 撤回比对 · 翻看前记下的都用它）：shell 模式里是「前缀 ＋ 字」。 */
    fun said(box: String): String = shell?.prefix.orEmpty() + box

    /** 退格：模式里框空着 ⇒ 出模式、这一下不进框（回 `true`）。 */
    fun backspace(box: String): Boolean {
        if (shell == null || box.isNotEmpty()) return false
        shell = null
        return true
    }

    /** 交出框里的字：模式里是「前缀 ＋ 字」、不带附件（[HandOff.Say]），交了出模式；不在模式里照常发（[HandOff.Send]）。 */
    fun handOff(box: String): HandOff {
        if (shell == null) return HandOff.Send(box)
        val out = said(box)
        shell = null
        return HandOff.Say(out)
    }

    /** 出模式（↑ 翻看之前）。 */
    fun leave() {
        shell = null
    }

    /** ↑↓ 选（到头接着绕）。 */
    fun move(down: Boolean) {
        if (rows.isNotEmpty()) sel = (sel + if (down) 1 else rows.size - 1) % rows.size
    }

    /** 取选中那一行并收起；没有行 ⇒ `null`、列表照开着。 */
    fun take(): ComposeRow? = rows.getOrNull(sel)?.also { close() }

    /** 收起（字留着；在途那一问作废）。 */
    fun close() {
        asked++
        shown = false
        rows = emptyList()
        said = null
        sel = 0
    }
}

/** 框里的字怎么交出去：照常发（随附件那一排）· shell 模式里的一句（不带附件，同［+］面板那几句走 `say`）。 */
internal sealed interface HandOff {
    data class Send(
        val text: String,
    ) : HandOff

    data class Say(
        val text: String,
    ) : HandOff
}

/** ➤ 此刻什么样：说不了 ⇒ 空；shell 模式里那一句不带附件，框空时 ➤ 灰着（不换成 ■）；不在模式里照 [sendable]。 */
internal fun sendableIn(
    shell: ShellMode?,
    sayOpen: Boolean?,
    text: String,
    attach: AttachUi?,
): Sendable =
    when {
        sayOpen == false -> Sendable.EMPTY
        shell == null -> sendable(text, attach)
        text.isBlank() -> Sendable.WAITING
        else -> Sendable.READY
    }

/** 交出框里的字：照常发（随附件那一排）；shell 模式那一句走 `say`（不带附件），`say` 不动草稿 ⇒ 这里清掉。 */
private fun handOff(
    hints: ComposeHints,
    text: String,
    actions: ChatInputActions,
) {
    when (val o = hints.handOff(text)) {
        is HandOff.Send -> actions.send(o.text)
        is HandOff.Say -> {
            actions.say(o.text)
            actions.editDraft("")
        }
    }
}

/** 选中一行之后做什么：点一行 · Tab ⇒ 只填；Enter ⇒ 照那一行那台判好的 `enter`。 */
internal fun pickedBy(
    row: ComposeRow,
    enter: Boolean,
): ComposeEnter = if (enter) row.enter else ComposeEnter.FILL

/**
 * ↑ 翻自己发过的（同电脑端 `composer.ts::flip`）：[count] 是那台那几轮的条数，[textAt] 是第几轮开头那一句的原文（不是人说的 · 取不回 ⇒ `null`，跳过）。
 * ↑ 更早、↓ 回来，到头停住，翻到底回到原草稿；改了字（[edited]）就脱离。
 */
internal class SaidFlip(
    private val count: () -> Int,
    private val textAt: suspend (Int) -> String?,
) {
    private var at: Int? = null
    private var draft = ""
    private var shown: String? = null
    private var asked = 0

    val flipping: Boolean get() = at != null

    /** 翻一下：回要填进框的字；没得翻 ⇒ `null`（框不动）。 */
    suspend fun flip(
        up: Boolean,
        current: String,
    ): String? {
        val n = count()
        val was = at
        val ask = ++asked
        val dir = if (up) -1 else 1
        var i = (was ?: n) + dir
        while (i in 0 until n) {
            val text = textAt(i)
            if (ask != asked) return null
            if (text != null) {
                if (was == null) draft = current
                at = i
                shown = text
                return text
            }
            i += dir
        }
        if (!up && was != null) {
            at = null
            shown = null
            return draft
        }
        return null
    }

    /** 框里的字变了：不是翻出来的那一句 ⇒ 脱离翻看。 */
    fun edited(now: String) {
        if (at != null && now != shown) {
            at = null
            shown = null
        }
    }
}

/** ↑↓ 归不归翻看：翻看着 ⇒ 都归；没在翻 ⇒ 只有 ↑ 在框空 · 光标在开头时归。 */
internal fun flipKey(
    up: Boolean,
    value: TextFieldValue,
    flipping: Boolean,
): Boolean = flipping || (up && (value.text.isEmpty() || (value.selection.collapsed && value.selection.start == 0)))

/**
 * 输入区：chip 上方那一行 · 输入框 · 下面一排［+］· 模型 · 权限档 ……… 发送 / 停止。
 * 新建会话（还没 sid）只有输入框与发送：草稿里的那几颗 chip 归新建会话那一屏。
 * 有附件那一排（[attach]）⇒ 画在输入框上方，➤ 灰到全传完。
 */
@Composable
internal fun ChatInputArea(
    state: ChatUiState,
    actions: ChatInputActions,
    attach: AttachUi? = null,
) {
    // `rememberSaveable`：转屏会重建 Activity，`remember` 的草稿会丢光。
    var draft by rememberSaveable(stateSaver = TextFieldValue.Saver) { mutableStateOf(TextFieldValue("")) }
    var sheet by remember { mutableStateOf<InputSheet?>(null) }
    val hints = remember(state.sid) { ComposeHints(actions.hint) }
    val live by rememberUpdatedState(hints)
    val scope = rememberCoroutineScope()
    // 问那台一次（字或光标变了 · 草稿 · 撤回 · 翻看 · 面板填进来的字）：shell 模式进出时框里换成它回的那份字；
    // 回来时已换了会话（换了一份 hints）⇒ 不动框。
    val ask = { v: TextFieldValue ->
        val h = hints
        scope.launch {
            val t = h.update(v.text, v.selection.start) { draft.text }
            if (t != null && live === h) draft = TextFieldValue(t, TextRange(t.length))
        }
        Unit
    }
    DraftIn(state, actions, hints, { draft }, ask) { draft = it }
    val pick = actions.attach?.let { rememberAttachPick(it) }
    val open = state.sid != null
    val tokens = LocalAppTokens.current
    // 输入区是骨架（`--bg-2`），输入框底 `--field-bg`、边 `--border-medium`、聚焦 `--accent`；➤ / ■ 是这一屏唯一的主按钮。
    Surface(color = tokens.bg2) {
        Column(Modifier.fillMaxWidth().padding(horizontal = tokens.spacing.sm, vertical = tokens.spacing.xs)) {
            chipLine(state)?.let { (text, warn) -> NoteLine(text, warn) }
            QueueRows(queueRows(state.queue, state.outbox, state.offline != null), actions)
            if (attach != null && actions.attach != null) {
                AttachArea(attach, actions.attach) {
                    actions.loadCommands()
                    sheet = InputSheet.Plus
                }
            }
            InputField(draft, { draft = it }, state.say, actions, hints, ask) { sheet = InputSheet.ConfirmRow(it) }
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(tokens.spacing.xs),
            ) {
                if (open) OpenChips(state, actions, plusOn = hints.shell == null) { sheet = it }
                Spacer(Modifier.weight(1f))
                SendOrStop(state.running, sendableIn(hints.shell, state.say?.open, draft.text, attach), actions, { handOff(hints, draft.text, actions) }) {
                    draft = TextFieldValue("")
                    hints.close()
                }
            }
        }
    }
    InputSheets(sheet, state, actions, pick, { sheet = it }) { text ->
        draft = TextFieldValue(text, TextRange(text.length))
        actions.editDraft(text)
        ask(draft)
    }
}

/**
 * 输入框本身 ＋ 浮在它上方的 `/` 补全列表（弹出层：盖住排队那一行、不挤版面、不抢焦点，锚在输入框那一格上）。
 * 字或光标变了（组字中不问）⇒ 问那台（[ComposeHints]）；补全里选中一行：Tab · 点一行只填，Enter 照那台判好的那一格（填了就发 · 先确认再发 ⇒ [confirm]）。
 * 接了硬键盘的 ↑↓ 见 [InputKeys]。
 */
@Composable
private fun InputField(
    draft: TextFieldValue,
    set: (TextFieldValue) -> Unit,
    say: SayLook?,
    actions: ChatInputActions,
    hints: ComposeHints,
    ask: (TextFieldValue) -> Unit,
    confirm: (ComposeRow) -> Unit,
) {
    val tokens = LocalAppTokens.current
    val scope = rememberCoroutineScope()
    val flip = remember(hints) { SaidFlip({ actions.turns().size }) { i -> actions.turns().getOrNull(i)?.let { actions.saidText(it) } } }
    // 存草稿存的是交出去的那一句（shell 模式里连前缀）。
    val save = { text: String -> actions.editDraft(hints.said(text)) }
    val fill = { text: String ->
        val v = TextFieldValue(text, TextRange(text.length))
        set(v)
        save(text)
        ask(v)
    }
    val picked = { row: ComposeRow, enter: Boolean ->
        fill(row.fill)
        when (pickedBy(row, enter)) {
            ComposeEnter.FILL -> Unit
            ComposeEnter.SEND -> {
                actions.send(row.fill)
                set(TextFieldValue(""))
            }
            ComposeEnter.CONFIRM -> confirm(row)
        }
    }
    val keys = InputKeys(hints, flip, scope, fill, picked, save)
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        if (hints.shown) HintPopup(hints, maxWidth) { picked(it, false) }
        OutlinedTextField(
            value = draft,
            onValueChange = { now ->
                set(edited(draft, now, save))
                flip.edited(now.text)
                // 组字中不问（组字结束那一下再问）；字与光标都没变 ⇒ 不问。
                if (now.composition == null && (now.text != draft.text || now.selection != draft.selection)) ask(now)
            },
            modifier = Modifier.fillMaxWidth().onPreviewKeyEvent { keys.key(it, draft) }.testTag(ChatTestTags.INPUT),
            enabled = say?.open != false,
            // shell 模式：框左头一颗标（那台写的字），占位换那台写的那一句。
            leadingIcon = hints.shell?.let { s -> { Text(s.mark, style = MaterialTheme.typography.labelMedium, color = tokens.accent) } },
            placeholder = { Text(hints.shell?.hint ?: say?.placeholder ?: copyText("chat.input.placeholder"), color = MaterialTheme.colorScheme.onSurfaceVariant) },
            singleLine = false,
            maxLines = INPUT_MAX_LINES,
            textStyle = MaterialTheme.typography.bodyLarge,
            shape = RoundedCornerShape(tokens.radius.l),
            colors =
                OutlinedTextFieldDefaults.colors(
                    focusedContainerColor = tokens.fieldBg,
                    unfocusedContainerColor = tokens.fieldBg,
                    focusedBorderColor = tokens.accent,
                    cursorColor = tokens.accent,
                ),
        )
    }
}

/**
 * 输入框上方那一排（名单 ＋ 待发，[queueRows]）：一条一行，限高 [QUEUE_ROWS_MAX] 行、多了框里滚，不往上顶流。没有一条 ⇒ 不画。
 * 那台离线（[QueueRows.stale]）⇒ 排头那一行说名单是上次所知（零行也出）；淡不淡逐行看（[queueRowAlpha]），不整排淡。
 */
@Composable
private fun QueueRows(
    q: QueueRows,
    actions: ChatInputActions,
) {
    q.stale?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis) }
    if (q.rows.isEmpty()) return
    Column(
        Modifier
            .fillMaxWidth()
            .heightIn(max = Touch.rowSingle * QUEUE_ROWS_MAX)
            .verticalScroll(rememberScrollState()),
    ) {
        q.rows.forEach { QueueRow(it, actions) }
    }
}

/** 一行：那一句此刻的样子（错误色 ⇐ 没送进会话 · 那台拒了）· 开头 ·［撤回］字按钮；淡不淡照 [queueRowAlpha]（同桌面）。 */
@Composable
private fun QueueRow(
    row: QueueRowFace,
    actions: ChatInputActions,
) {
    val tokens = LocalAppTokens.current
    val faint = MaterialTheme.colorScheme.onSurfaceVariant
    Row(
        Modifier
            .fillMaxWidth()
            .alpha(queueRowAlpha(row))
            .heightIn(min = Touch.rowSingle)
            .testTag(if (row.listed) ChatTestTags.QUEUE else ChatTestTags.OUTBOX),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(tokens.spacing.sm),
    ) {
        Text(row.state, style = MaterialTheme.typography.bodySmall, color = if (row.error) tokens.errorText else MaterialTheme.colorScheme.onSurface, maxLines = 1)
        Text(row.head, Modifier.weight(1f), style = MaterialTheme.typography.bodySmall, color = faint, maxLines = 1, overflow = TextOverflow.Ellipsis)
        // 撤不回（新建会话随起交着的头一句）⇒ 不摆［撤回］。
        if (row.withdrawable) SecondaryButton(onClick = { if (row.listed) actions.cancelQueued(row.id) else actions.withdraw(row.id) }) { Text(copyText("kit.act.revert")) }
    }
}

/** 那一排至多几行高（同桌面）。 */
private const val QUEUE_ROWS_MAX = 3

/** 已有的那条才有的那几颗：［+］· 模型 · 权限档（点了升起哪一个抽屉经 [open]）。 */
@Composable
private fun OpenChips(
    state: ChatUiState,
    actions: ChatInputActions,
    plusOn: Boolean = true,
    open: (InputSheet) -> Unit,
) {
    val busy = state.model.pending != null || state.permission.pending != null
    val plus = copyText("mobPlus.sheet.title")
    SecondaryButton(
        onClick = {
            actions.loadCommands()
            open(InputSheet.Plus)
        },
        enabled = plusOn,
        modifier = Modifier.semantics { contentDescription = plus }.testTag(ChatTestTags.PLUS),
    ) { PhIcon(Ph.Plus, contentDescription = null) }
    SwitchChipView(state.model, copyText("session.model.title"), enabled = !busy && state.model.blocked == null, tag = ChatTestTags.MODEL_CHIP) {
        actions.loadPicks()
        open(InputSheet.Models)
    }
    SwitchChipView(state.permission, copyText("session.permission.title"), enabled = !busy && state.permission.blocked == null, tag = ChatTestTags.PERMISSION_MODE) {
        actions.loadPicks()
        open(InputSheet.Modes)
    }
}

/** 输入框改了一下：字变了才存草稿（只挪光标不算）。 */
private fun edited(
    was: TextFieldValue,
    now: TextFieldValue,
    save: (String) -> Unit,
): TextFieldValue {
    if (now.text != was.text) save(now.text)
    return now
}

/** 草稿 · 撤回回到框里：填了照样问那台一次（以前缀开头的照回包进 shell 模式）。 */
@Composable
private fun DraftIn(
    state: ChatUiState,
    actions: ChatInputActions,
    hints: ComposeHints,
    draft: () -> TextFieldValue,
    ask: (TextFieldValue) -> Unit,
    set: (TextFieldValue) -> Unit,
) {
    RestoreDraft(state.draft, draft()) {
        set(it)
        ask(it)
    }
    // 撤回：比对与拼接都照交出去的那一句（连前缀；模式里框空 ⇒ 空），先出模式、整句放回框里，再照回包进。
    Recalled(state.recall, { draft().text.let { t -> if (t.isEmpty()) "" else hints.said(t) } }) {
        hints.leave()
        set(it)
        actions.editDraft(it.text)
        ask(it)
    }
}

/** 上次没发的草稿（本地存的）：框里还空着才填，不盖掉已经打的字。 */
@Composable
private fun RestoreDraft(
    saved: String?,
    current: TextFieldValue,
    set: (TextFieldValue) -> Unit,
) {
    LaunchedEffect(saved) {
        if (saved != null && current.text.isEmpty()) set(TextFieldValue(saved, TextRange(saved.length)))
    }
}

/**
 * ［撤回］撤掉的那一句回到输入框：框空 ⇒ 就是它；框里已是它 ⇒ 不动；框里有别的字 ⇒ 另起一行接在后面，不丢字（同桌面 `composer.ts`）。
 * [current] 是此刻交出去会是的那一句（shell 模式里连前缀；模式里框空 ⇒ 空）。
 */
@Composable
private fun Recalled(
    recall: Recall?,
    current: () -> String,
    set: (TextFieldValue) -> Unit,
) {
    LaunchedEffect(recall) {
        val r = recall ?: return@LaunchedEffect
        val now = current()
        if (now == r.text) return@LaunchedEffect
        val text = if (now.isEmpty()) r.text else "$now\n${r.text}"
        set(TextFieldValue(text, TextRange(text.length)))
    }
}

/** 此刻升起的那一个抽屉 / 确认框（[set] 换成别的或 `null` 收起；[fill] 把字填进输入框）。 */
@Composable
private fun InputSheets(
    sheet: InputSheet?,
    state: ChatUiState,
    actions: ChatInputActions,
    pick: ((AttachSource) -> Unit)?,
    set: (InputSheet?) -> Unit,
    fill: (String) -> Unit,
) {
    when (sheet) {
        InputSheet.Models ->
            PickSheet(copyText("session.model.title"), state.picks, { listOfNotNull(it.modelDefault) + it.models }, state.model.value, { it.modelNote }, { set(null) }) {
                val next = afterModelPick(it)
                if (next != null) set(next) else actions.switchModel(it, null)
            }
        is InputSheet.Efforts -> EffortSheet(sheet.model, { set(null) }) { actions.switchModel(sheet.model, it) }
        InputSheet.Modes -> PickSheet(copyText("session.permission.title"), state.picks, { it.modes }, state.permission.value, { null }, { set(null) }) { actions.switchPermission(it) }
        InputSheet.Plus, InputSheet.Commands, InputSheet.Skills ->
            PlusSheet(
                at = sheet,
                view = state.commands,
                pick =
                    pick?.let { p ->
                        { source: AttachSource ->
                            set(null)
                            p(source)
                        }
                    },
                go = set,
                close = { set(null) },
                fill = { text ->
                    set(null)
                    fill(text)
                },
                say = { text ->
                    set(null)
                    actions.say(text)
                },
                confirmClear = { set(InputSheet.Clear(it)) },
            )
        is InputSheet.Clear ->
            ClearDialog(
                onCancel = { set(null) },
                onClear = {
                    set(null)
                    actions.say(sheet.text)
                },
            )
        is InputSheet.ConfirmRow ->
            ConfirmRowDialog(
                sheet.row,
                onCancel = { set(null) },
                onSend = {
                    set(null)
                    actions.send(sheet.row.fill)
                    fill("")
                },
            )
        null -> Unit
    }
}

/** 此刻升起的是哪一个（同一刻只一个）。 */
internal sealed interface InputSheet {
    data object Models : InputSheet

    data object Modes : InputSheet

    data object Plus : InputSheet

    data object Commands : InputSheet

    data object Skills : InputSheet

    /** 清空会话的确认框：确认了送 [text]。 */
    data class Clear(
        val text: String,
    ) : InputSheet

    /** 补全列表里 Enter 选了一条先确认的命令：确认了发 [row] 的 `fill`。 */
    data class ConfirmRow(
        val row: ComposeRow,
    ) : InputSheet

    /** 换到 [model] 之前选推理档那一屏（那个模型有档才升起，见 [afterModelPick]）。 */
    data class Efforts(
        val model: AgentPick,
    ) : InputSheet
}

/** 点了一个模型之后：它有推理档 ⇒ 升起选档那一屏；没有 ⇒ `null`（当场换、不带档）。 */
internal fun afterModelPick(model: AgentPick): InputSheet.Efforts? = if (model.efforts.isNullOrEmpty()) null else InputSheet.Efforts(model)

/** 选档那一屏列的：各档照那台的先后与字，`true` ＝ 那一家的缺省档（勾上）。 */
internal fun effortRows(model: AgentPick): List<Pair<AgentPick, Boolean>> = model.efforts.orEmpty().map { it to (it.value == model.defaultEffort) }

/**
 * 换到 [model] 之前选推理档：标题「推理档」，各档照 [effortRows]；点一档 ⇒ 收起、[pick] 那一档的原值。
 * 聊天输入区与终端屏面板共用这一个。
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun EffortSheet(
    model: AgentPick,
    close: () -> Unit,
    pick: (String) -> Unit,
) {
    ModalBottomSheet(onDismissRequest = close, modifier = Modifier.testTag(ChatTestTags.PICK_SHEET)) {
        Column(Modifier.navigationBarsPadding().padding(bottom = LocalAppTokens.current.spacing.lg)) {
            SheetTitle(copyText("session.effort.title"))
            effortRows(model).forEach { (e, on) ->
                SheetRow(e.text, end = if (on) Glyphs.CHECK else null) {
                    close()
                    pick(e.value)
                }
            }
        }
    }
}

/**
 * chip 上方那一行写什么（纯函数，判据读）：换的结局没成 · 动作没送到那一句（`true` ＝ 琥珀）优先；否则此刻不能换的那一句（灰）；
 * 两颗为同一个原因不能换只写一遍。都没有 ⇒ `null`。
 */
internal fun chipLine(state: ChatUiState): Pair<String, Boolean>? =
    state.note?.let { it to true } ?: (state.model.blocked ?: state.permission.blocked)?.let { it to false }

/** chip 上方那一行：都是那台写好的那一句。 */
@Composable
private fun NoteLine(
    text: String,
    warn: Boolean,
) {
    Text(
        text,
        modifier = Modifier.fillMaxWidth().padding(vertical = LocalAppTokens.current.spacing.xs).testTag(ChatTestTags.NOTE),
        style = MaterialTheme.typography.bodySmall,
        color = if (warn) LocalAppTokens.current.warn else MaterialTheme.colorScheme.onSurfaceVariant,
    )
}

/** 一颗 chip：读回过 ⇒ 读回的字；没读回过 ⇒ 这颗是什么；正在换 ⇒ 原位转圈、写换成的那一项。 */
@Composable
private fun SwitchChipView(
    chip: SwitchChip,
    label: String,
    enabled: Boolean,
    tag: String,
    onClick: () -> Unit,
) {
    AssistChip(
        onClick = onClick,
        enabled = enabled,
        modifier = Modifier.testTag(tag),
        label = { Text(chipText(chip, label), maxLines = 1, overflow = TextOverflow.Ellipsis) },
        leadingIcon =
            if (chip.pending != null) {
                { CircularProgressIndicator(Modifier.size(14.dp).testTag(ChatTestTags.CHIP_SPINNER), strokeWidth = 2.dp) }
            } else {
                null
            },
        trailingIcon = { PhIcon(Ph.CaretDown, contentDescription = null, size = Touch.iconInline) },
    )
}

/** chip 上写什么（纯函数，判据读）：正在换 ⇒ 换成的那一项；读回过 ⇒ 读回的字；都没有 ⇒ 这颗是什么。 */
internal fun chipText(
    chip: SwitchChip,
    label: String,
): String = chip.pending?.text ?: chip.text ?: label

/** 输入框照脸上 `can.say` 的样子：占位那一句（那台写好的）· 框能不能写。去终端只有顶栏「终端」那一颗，框旁不另放。 */
data class SayLook(
    val placeholder: String,
    val open: Boolean,
)

/**
 * 纯函数，判据读：脸上 `can.say` 是 yes ⇒ 占位是 `hint`；no ⇒ 框与 ➤ 灰着、占位是 `why`。
 * 流断着 · 还没收到脸 ⇒ `null`（照常：断着发的成待发）。只照那台判好的画，不另判。
 */
internal fun sayLook(
    down: Boolean,
    can: SessionCan?,
): SayLook? =
    when (val say = can?.say?.takeIf { !down }) {
        null -> null
        is CanSay.Yes -> SayLook(say.hint, open = true)
        is CanSay.No -> SayLook(say.why, open = false)
    }

/** ➤ 此刻怎样：框里没字也没附件 · 附件还没全落好（灰）· 能发。 */
internal enum class Sendable { EMPTY, WAITING, READY }

/** 纯函数，判据读：没字没附件 ⇒ [Sendable.EMPTY]；有附件没落好 ⇒ [Sendable.WAITING]；否则能发（只有附件、没字也能发）。 */
internal fun sendable(
    text: String,
    attach: AttachUi?,
): Sendable =
    when {
        text.isBlank() && attach?.cards.isNullOrEmpty() -> Sendable.EMPTY
        attach?.ready == false -> Sendable.WAITING
        else -> Sendable.READY
    }

@Composable
private fun SendOrStop(
    running: Boolean,
    can: Sendable,
    actions: ChatInputActions,
    send: () -> Unit,
    clear: () -> Unit,
) {
    // 运行中且框里没字、没附件 ⇒ 停止；二选一，不并存。输入框只在那台说说不了时锁（[sayLook]）。
    if (running && can == Sendable.EMPTY) {
        SendButton(Ph.Stop, copyText("composer.input.stop"), enabled = true, onClick = actions.stop, modifier = Modifier.testTag(ChatTestTags.STOP))
    } else {
        SendButton(
            Ph.PaperPlaneRight,
            copyText("mobChat.input.send"),
            enabled = can == Sendable.READY,
            onClick = {
                send()
                clear()
            },
            modifier = Modifier.testTag(ChatTestTags.SEND),
        )
    }
}

/** 发送 / 停止：主按钮（`--accent-strong` 底 ＋ 白图标），命中区 48 dp；没字时灰掉（0.45）。无障碍名照文案表。 */
@Composable
private fun SendButton(
    icon: Ph,
    label: String,
    enabled: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    FilledIconButton(
        onClick = onClick,
        enabled = enabled,
        modifier = modifier.size(Touch.target).semantics { contentDescription = label },
        shape = RoundedCornerShape(LocalAppTokens.current.radius.m),
        colors =
            IconButtonDefaults.filledIconButtonColors(
                disabledContainerColor = MaterialTheme.colorScheme.primary.copy(alpha = LocalAppTokens.current.disabledAlpha),
                disabledContentColor = MaterialTheme.colorScheme.onPrimary.copy(alpha = LocalAppTokens.current.disabledAlpha),
            ),
    ) {
        PhIcon(icon, contentDescription = null)
    }
}

/** 模型 · 权限档的抽屉：那台给的那几项（模型的第一项是那台的「默认」），上一次换成了的那一项勾上；底下一行灰字照那台的。点一项 ⇒ 收起、chip 原位转圈。 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun PickSheet(
    title: String,
    picks: Picks?,
    of: (Picks) -> List<AgentPick>,
    current: String?,
    note: (Picks) -> String?,
    close: () -> Unit,
    pick: (AgentPick) -> Unit,
) {
    ModalBottomSheet(onDismissRequest = close, modifier = Modifier.testTag(ChatTestTags.PICK_SHEET)) {
        Column(Modifier.navigationBarsPadding().padding(bottom = LocalAppTokens.current.spacing.lg)) {
            SheetTitle(title)
            when {
                picks == null -> SheetLine(copyText("kit.state.reading"))
                picks.error != null -> SheetLine(picks.error)
                else -> {
                    of(picks).forEach { p ->
                        SheetRow(p.text, end = if (p.value == current) Glyphs.CHECK else null) {
                            close()
                            pick(p)
                        }
                    }
                    note(picks)?.let { SheetLine(it) }
                }
            }
        }
    }
}

/**
 * ［+］面板：头一排拍照 · 图片 · 文件（这条会话有附件那一排才有，[pick]）；命令 › · Skill ›（那台给这条会话的那一份）；
 * 分隔线下两个一次性动作：压缩上下文 · 清空会话。
 * 在不在 · 说哪一句 · 先不先确认都照那份清单的 `compact` / `clear`（那台给的）。点命令 · Skill 只填进输入框。
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun PlusSheet(
    at: InputSheet,
    view: CommandsView,
    pick: ((AttachSource) -> Unit)?,
    go: (InputSheet) -> Unit,
    close: () -> Unit,
    fill: (String) -> Unit,
    say: (String) -> Unit,
    confirmClear: (String) -> Unit,
) {
    ModalBottomSheet(onDismissRequest = close, modifier = Modifier.testTag(ChatTestTags.PLUS_SHEET)) {
        Column(Modifier.navigationBarsPadding().padding(bottom = LocalAppTokens.current.spacing.lg)) {
            val list = (view as? CommandsView.Ready)?.list
            when {
                at != InputSheet.Plus && list != null -> CommandList(at, list, back = { go(InputSheet.Plus) }, fill = fill)
                else -> {
                    SheetTitle(copyText("mobPlus.sheet.title"))
                    pick?.let { PlusAttachRow(it) }
                    when (view) {
                        CommandsView.Idle, CommandsView.Loading -> SheetLine(copyText("kit.state.reading"))
                        is CommandsView.Failed -> SheetLine(view.why)
                        is CommandsView.Ready -> PlusRows(view.list, go, say, confirmClear)
                    }
                }
            }
        }
    }
}

@Composable
private fun PlusRows(
    list: SessionCommands,
    go: (InputSheet) -> Unit,
    say: (String) -> Unit,
    confirmClear: (String) -> Unit,
) {
    SheetRow(copyText("detail.label.command"), end = "${list.commands.size}", next = true, enabled = list.commands.isNotEmpty(), tag = ChatTestTags.PLUS_COMMANDS) { go(InputSheet.Commands) }
    SheetRow(copyText("mobPlus.row.skills"), end = "${list.skills.size}", next = true, enabled = list.skills.isNotEmpty(), tag = ChatTestTags.PLUS_SKILLS) { go(InputSheet.Skills) }
    val acts = oneShots(list)
    if (acts.isNotEmpty()) HorizontalDivider(Modifier.padding(vertical = LocalAppTokens.current.spacing.xs))
    acts.forEach { (label, a) -> SheetRow(label) { if (a.confirm) confirmClear(a.say) else say(a.say) } }
}

/** 命令 › · Skill › 那一页：命令按那台写的「住哪」分组；点一行只填进输入框。 */
@Composable
private fun CommandList(
    at: InputSheet,
    list: SessionCommands,
    back: () -> Unit,
    fill: (String) -> Unit,
) {
    val skills = at == InputSheet.Skills
    Row(verticalAlignment = Alignment.CenterVertically) {
        SecondaryButton(onClick = back) { Text(copyText("mobKit.act.back")) }
        Text(
            if (skills) copyText("mobPlus.row.skills") else copyText("detail.label.command"),
            style = MaterialTheme.typography.titleMedium,
        )
        Spacer(Modifier.width(LocalAppTokens.current.spacing.sm))
        Text("${if (skills) list.skills.size else list.commands.size}", color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
    LazyColumn(Modifier.heightIn(max = LIST_MAX_HEIGHT.dp).testTag(ChatTestTags.COMMAND_LIST)) {
        if (skills) {
            items(list.skills, key = { "skill:" + it.name }) { k -> SheetRow(k.name, sub = k.text) { fill(k.say) } }
        } else {
            groupsOf(list.commands).forEach { (head, rows) ->
                item(key = "head:$head") { SheetHead(head) }
                items(rows, key = { "cmd:" + it.scope + it.name }) { c ->
                    SheetRow(SLASH + c.name, sub = c.text, end = commandMarks(c).joinToString(copyText("kit.text.sep")).ifEmpty { null }) { fill(commandDraft(c)) }
                }
            }
        }
        items(list.problems) { SheetLine(it) }
    }
}

/** 点一条命令填进输入框的字（那台说的：`/name ` 带一个空格，停在那里等补参数或按 ➤）。 */
internal fun commandDraft(c: SessionCommand): String = "$SLASH${c.name} "

/** 命令按那台写的「住哪」那一格分组，组序照清单里第一次出现的序（那台排好了：内置 · 本项目 · 用户级）。 */
internal fun groupsOf(commands: List<SessionCommand>): List<Pair<String, List<SessionCommand>>> = commands.groupBy { it.scopeText }.toList()

/** ［+］面板分隔线下那两个一次性动作：那份清单里给了哪一个画哪一个（行字是骨架，说的那一句与先不先确认是那台的）。 */
internal fun oneShots(list: SessionCommands): List<Pair<String, SessionAct>> =
    listOfNotNull(list.compact?.let { copyText("mobPlus.row.compact") to it }, list.clear?.let { copyText("mobPlus.row.clear") to it })

/** 一条命令行尾的标（那台写好的「带参数」「先确认」，有才画）。 */
internal fun commandMarks(c: SessionCommand): List<String> = listOfNotNull(c.needsArgsText, c.confirmText)

/** 清空会话的确认框：默认焦点在「取消」；「清空」用主按钮（原对话还在会话列表里，不是撤不回的事）。 */
@Composable
private fun ClearDialog(
    onCancel: () -> Unit,
    onClear: () -> Unit,
) {
    val cancel = remember { FocusRequester() }
    AlertDialog(
        onDismissRequest = onCancel,
        modifier = Modifier.testTag(ChatTestTags.CLEAR_DIALOG),
        title = { Text(copyText("mobPlus.row.clear")) },
        text = { Text(copyText("session.clear.body")) },
        dismissButton = { SecondaryButton(onClick = onCancel, modifier = Modifier.focusRequester(cancel)) { Text(copyText("kit.dialog.cancel")) } },
        confirmButton = { Button(onClick = onClear, modifier = Modifier.testTag(ChatTestTags.CLEAR_OK)) { Text(copyText("session.clear.ok")) } },
    )
    LaunchedEffect(Unit) { runCatching { cancel.requestFocus() } }
}

@Composable
private fun SheetTitle(text: String) {
    Text(text, modifier = Modifier.padding(horizontal = LocalAppTokens.current.spacing.lg, vertical = LocalAppTokens.current.spacing.sm), style = MaterialTheme.typography.titleMedium)
}

@Composable
private fun SheetHead(text: String) {
    Text(
        text,
        modifier = Modifier.padding(horizontal = LocalAppTokens.current.spacing.lg, vertical = LocalAppTokens.current.spacing.xs),
        style = MaterialTheme.typography.labelMedium,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
    )
}

@Composable
private fun SheetLine(text: String) {
    Text(
        text,
        modifier = Modifier.padding(horizontal = LocalAppTokens.current.spacing.lg, vertical = LocalAppTokens.current.spacing.sm),
        color = MaterialTheme.colorScheme.onSurfaceVariant,
    )
}

/** 一行（命中区 48 dp 起）：主字 · 第二行灰字 · 行尾（条数 › / 勾）。 */
@Composable
private fun SheetRow(
    text: String,
    sub: String? = null,
    end: String? = null,
    /** 点了进下一层 ⇒ 行尾画一颗 caret。 */
    next: Boolean = false,
    enabled: Boolean = true,
    tag: String? = null,
    onClick: () -> Unit,
) {
    val tokens = LocalAppTokens.current
    Row(
        modifier =
            Modifier
                .fillMaxWidth()
                .heightIn(min = 48.dp)
                .clickable(enabled = enabled, onClick = onClick)
                .let { if (tag != null) it.testTag(tag) else it }
                .padding(horizontal = tokens.spacing.lg, vertical = tokens.spacing.sm),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(text, color = if (enabled) MaterialTheme.colorScheme.onSurface else tokens.textFaint)
            sub?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 2, overflow = TextOverflow.Ellipsis) }
        }
        end?.let { Text(it, color = MaterialTheme.colorScheme.onSurfaceVariant) }
        if (next) PhIcon(Ph.CaretRight, contentDescription = null, size = Touch.iconInline, tint = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/**
 * 接了硬键盘的那几键（软键盘不出方向键）：列表开着 ⇒ ↑↓ 选 · Tab 填 · Enter 照那一行（没有行 ⇒ Enter 归框）；
 * 没开着 ⇒ ↑↓ 归不归翻看照 [flipKey]。认了 ⇒ `true`（这一下不进框）。
 */
private class InputKeys(
    private val hints: ComposeHints,
    private val flip: SaidFlip,
    private val scope: CoroutineScope,
    private val fill: (String) -> Unit,
    private val picked: (ComposeRow, Boolean) -> Unit,
    /** 存草稿（出了模式那一下照新的那一句再存一次）。 */
    private val save: (String) -> Unit,
) {
    fun key(
        ev: KeyEvent,
        draft: TextFieldValue,
    ): Boolean {
        if (ev.type != KeyEventType.KeyDown) return false
        val held = ev.isShiftPressed || ev.isCtrlPressed || ev.isAltPressed || ev.isMetaPressed
        return when {
            // shell 模式里 Shift+Enter 不换行。
            shellEnter(ev) -> true
            held -> false
            shellBack(ev.key, draft) -> true
            hints.shown -> listKey(ev.key)
            else -> flipped(ev.key, draft)
        }
    }

    private fun shellEnter(ev: KeyEvent): Boolean {
        val enter = ev.key == Key.Enter || ev.key == Key.NumPadEnter
        return enter && ev.isShiftPressed && hints.shell != null
    }

    /** shell 模式里框空时退格 ⇒ 出模式，草稿照出了模式的那一句再存一次。 */
    private fun shellBack(
        k: Key,
        draft: TextFieldValue,
    ): Boolean = (k == Key.Backspace && hints.backspace(draft.text)).also { if (it) save(draft.text) }

    /** 列表开着：↑↓ 选 · Tab 填 · Enter 照那一行（没有行 ⇒ Enter 归框）。 */
    private fun listKey(k: Key): Boolean =
        when (k) {
            Key.DirectionUp, Key.DirectionDown -> true.also { hints.move(down = k == Key.DirectionDown) }
            Key.Tab -> true.also { hints.take()?.let { row -> picked(row, false) } }
            Key.Enter, Key.NumPadEnter -> hints.take()?.let { row -> picked(row, true) } != null
            else -> false
        }

    /** 列表没开着：↑↓ 归不归翻看照 [flipKey]。 */
    private fun flipped(
        k: Key,
        draft: TextFieldValue,
    ): Boolean {
        if (k != Key.DirectionUp && k != Key.DirectionDown) return false
        val up = k == Key.DirectionUp
        if (!flipKey(up, draft, flip.flipping)) return false
        // 翻看先出模式（填进来的字以前缀开头的，照回包再进）。
        val before = hints.said(draft.text)
        hints.leave()
        scope.launch {
            val got = flip.flip(up, before)
            // 没得翻：框里原样放回（连前缀，照回包再进模式）。
            when {
                got != null -> fill(got)
                before != draft.text -> fill(before)
            }
        }
        return true
    }
}

/** 弹出层放在锚（输入框那一格）正上方、左边对齐。 */
private object AboveAnchor : PopupPositionProvider {
    override fun calculatePosition(
        anchorBounds: IntRect,
        windowSize: IntSize,
        layoutDirection: LayoutDirection,
        popupContentSize: IntSize,
    ): IntOffset = IntOffset(anchorBounds.left, anchorBounds.top - popupContentSize.height)
}

/** 补全列表：照回包的行画（选中那一行底色深一档）；没有行 ⇒ 那一句（无匹配 · 那台那一句）。点一行 ＝ Tab。不抢输入框的焦点。 */
@Composable
private fun HintPopup(
    hints: ComposeHints,
    width: Dp,
    tap: (ComposeRow) -> Unit,
) {
    val tokens = LocalAppTokens.current
    Popup(popupPositionProvider = AboveAnchor, properties = PopupProperties(focusable = false)) {
        Surface(
            modifier = Modifier.width(width).testTag(ChatTestTags.HINT_LIST),
            color = tokens.bg2,
            shape = RoundedCornerShape(tokens.radius.m),
            shadowElevation = tokens.spacing.xs,
        ) {
            Column(Modifier.heightIn(max = Touch.rowSingle * HINT_ROWS_MAX).verticalScroll(rememberScrollState())) {
                hints.rows.forEachIndexed { i, r -> HintRow(r, i == hints.sel) { tap(r) } }
                if (hints.rows.isEmpty()) hints.said?.let { SheetLine(it) }
            }
        }
    }
}

@Composable
private fun HintRow(
    r: ComposeRow,
    selected: Boolean,
    onClick: () -> Unit,
) {
    val tokens = LocalAppTokens.current
    val faint = MaterialTheme.colorScheme.onSurfaceVariant
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = Touch.rowSingle)
            .background(if (selected) tokens.selectedBg else Color.Transparent)
            .clickable(onClick = onClick)
            .padding(horizontal = tokens.spacing.sm)
            .testTag(ChatTestTags.HINT_ROW),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(tokens.spacing.sm),
    ) {
        Text(hintName(r), maxLines = 1)
        Text(r.text.orEmpty(), Modifier.weight(1f), style = MaterialTheme.typography.bodySmall, color = faint, maxLines = 1, overflow = TextOverflow.Ellipsis)
        r.marks.forEach { Text(it, style = MaterialTheme.typography.labelSmall, color = faint, maxLines = 1) }
    }
}

/** 一行的名字：`/name`，名字里打中的那一段（那台给的 UTF-16 区间）加粗。 */
internal fun hintName(r: ComposeRow): AnnotatedString =
    buildAnnotatedString {
        append(SLASH)
        val h = r.hit
        if (h == null) {
            append(r.name)
        } else {
            val from = h.p0.toInt().coerceIn(0, r.name.length)
            val to = h.p1.toInt().coerceIn(from, r.name.length)
            append(r.name.substring(0, from))
            withStyle(SpanStyle(fontWeight = FontWeight.Bold)) { append(r.name.substring(from, to)) }
            append(r.name.substring(to))
        }
    }

/** 补全列表里 Enter 选了一条先确认的：标题 `/name`、正文那一行的简介；确认了才发。 */
@Composable
private fun ConfirmRowDialog(
    row: ComposeRow,
    onCancel: () -> Unit,
    onSend: () -> Unit,
) {
    val cancel = remember { FocusRequester() }
    AlertDialog(
        onDismissRequest = onCancel,
        modifier = Modifier.testTag(ChatTestTags.HINT_CONFIRM),
        title = { Text(SLASH + row.name) },
        text = row.text?.let { t -> { Text(t) } },
        dismissButton = { SecondaryButton(onClick = onCancel, modifier = Modifier.focusRequester(cancel)) { Text(copyText("kit.dialog.cancel")) } },
        confirmButton = { Button(onClick = onSend) { Text(copyText("mobChat.input.send")) } },
    )
    LaunchedEffect(Unit) { runCatching { cancel.requestFocus() } }
}

/** 补全列表至多露几行（多了框里滚）。 */
private const val HINT_ROWS_MAX = 8
private const val INPUT_MAX_LINES = 4
private const val LIST_MAX_HEIGHT = 480
private const val SLASH = "/"
