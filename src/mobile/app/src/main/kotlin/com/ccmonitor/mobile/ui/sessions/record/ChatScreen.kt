package com.ccmonitor.mobile.ui.sessions.record

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.unit.dp
import com.ccmonitor.mobile.core.claude.model.SaidImage
import com.ccmonitor.mobile.core.claude.model.searchableText
import com.ccmonitor.mobile.core.copy.copyText
import com.ccmonitor.mobile.core.ui.button.SecondaryButton
import com.ccmonitor.mobile.core.ui.feedback.ErrorLine
import com.ccmonitor.mobile.core.ui.icon.Ph
import com.ccmonitor.mobile.core.ui.icon.PhIcon
import com.ccmonitor.mobile.core.ui.theme.LocalAppTokens
import com.ccmonitor.mobile.core.ui.theme.Touch
import com.ccmonitor.mobile.core.wire.gen.Doc
import com.ccmonitor.mobile.core.wire.gen.HlCode
import com.ccmonitor.mobile.core.wire.gen.SegHl
import com.ccmonitor.mobile.ui.claude.ClaudeReadingPane
import com.ccmonitor.mobile.ui.claude.LocalMdDoc
import com.ccmonitor.mobile.ui.claude.LocalSaidImages
import com.ccmonitor.mobile.ui.claude.LocalSegHl
import com.ccmonitor.mobile.ui.common.CopyDetailButton
import com.ccmonitor.mobile.ui.sessions.asks.AwaitingStep
import com.ccmonitor.mobile.ui.sessions.record.attach.AttachUi
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.filter
import kotlinx.coroutines.launch

/**
 * 聊天面：正文（[ChatTranscript]）＋ 输入行。
 */
@Composable
fun ChatScreen(
    state: ChatUiState,
    actions: ChatInputActions,
    modifier: Modifier = Modifier,
    /** 上滑到顶时请求再载更早的一段。 */
    onLoadOlder: () -> Unit = {},
    /** 过程行的开合 · 跳到第一处失败。 */
    process: ProcessActions = ProcessActions(),
    /** 回退框的开合（那一段的段首条 id）。 */
    onBranch: (String) -> Unit = {},
    /** 流里在等的那一步（那张工具卡上标它）。 */
    awaiting: AwaitingStep? = null,
    /** 需手动那一块（钉条 ＋ 答题抽屉），贴在输入框上方。 */
    needs: @Composable () -> Unit = {},
    /** 输入框上方那一排附件此刻的样子；这条会话没有那一排 ⇒ `null`。 */
    attach: AttachUi? = null,
    /** 视口贴不贴着底（变了才报）：会话照它决定丢不丢离视口远的旧页。 */
    onFollow: (Boolean) -> Unit = {},
    /** 人说的那一句里的图：画到那一格时按引用取字节（取不到 ⇒ `null`，留占位）。 */
    loadImage: suspend (SaidImage) -> ByteArray? = { null },
    /** 助手正文一段的代码高亮：建好那一段时拉（拉不到 ⇒ `null`，照纯字）。 */
    loadHl: suspend (List<HlCode>) -> SegHl? = { null },
    /** 思考展开那一刻：原文交那台解析成块树（问不到 ⇒ `null`，照原文的字）。 */
    loadDoc: suspend (String) -> Doc? = { null },
) {
    CompositionLocalProvider(LocalSaidImages provides loadImage, LocalSegHl provides loadHl, LocalMdDoc provides loadDoc) {
        Column(modifier.fillMaxSize()) {
            ChatTranscript(state = state, modifier = Modifier.weight(1f), onLoadOlder = onLoadOlder, process = process, onBranch = onBranch, awaiting = awaiting, said = actions.said, onFollow = onFollow)
            needs()
            // 送没送到贴在那条消息旁边（`UserText.deliveryText`），这里不另起横幅。
            ChatInputArea(state = state, actions = actions, attach = attach)
        }
    }
}

/**
 * 一条会话的正文：渲染直接用 [ClaudeReadingPane]，单元来自 [ChatSession]（核心的通用记录 ⇒ `RecordUnits`）。
 * 手机上看正文只有这一处（终端屏不带阅读子页）。
 */
@Suppress("DEPRECATION") // LocalClipboard 是新 API 但只有 suspend 接口
@Composable
fun ChatTranscript(
    state: ChatUiState,
    modifier: Modifier = Modifier,
    onLoadOlder: () -> Unit = {},
    process: ProcessActions = ProcessActions(),
    onBranch: (String) -> Unit = {},
    awaiting: AwaitingStep? = null,
    /** 自己那句的长按与就地编辑（[SaidEdit]）；不给 ⇒ 不出。 */
    said: SaidActions? = null,
    /** 视口贴不贴着底（变了才报）。 */
    onFollow: (Boolean) -> Unit = {},
) {
    val listState = rememberLazyListState()
    val clipboard = LocalClipboardManager.current
    val hooks = saidHooks(state, said) { clipboard.setText(AnnotatedString(it)) }

    // 前面插入历史后滚动位置靠 Compose 按 key 自己恢复，前提是 `LazyColumn` 用内容派生的稳定 key。

    // 贴着底（[following]）：一开始是；之后每次滚动停下时看停在哪 —— 停在底 ⇒ 还贴着，停在别处（人往上翻了）⇒ 不贴了。
    // 新内容来了只在贴着底时跟到底，往上翻看历史时不拽回去。
    // 贴不贴着底与往上翻着时停在哪一行跟着进程重建回来（[KeepChatScroll]）。
    val followState = rememberSaveable { mutableStateOf(true) }
    var following by followState
    LaunchedEffect(listState) {
        snapshotFlow { listState.isScrollInProgress }.drop(1).filter { !it }.collect { following = !listState.canScrollForward }
    }
    val keys = remember(state.stream) { state.stream.map { it.key } }
    KeepChatScroll(listState, keys, followState) { listState.scrollToItem((listState.layoutInfo.totalItemsCount - 1).coerceAtLeast(0), Int.MAX_VALUE) }
    // 贴着底才丢离视口远的旧页（会话那头判）：变了就报。
    LaunchedEffect(following) { onFollow(following) }

    // 到顶 ⇒ 请求更早的一段（判法见 [loadOlderNow]）。
    // 注意：判据必须整个进 `derivedStateOf`；漏在效果体里的变量不在 key 里，效果拿过时快照判一次就不再重跑。
    // 内容不满一屏时会先把视口填满，填满后 `firstVisibleItemIndex` 不再恒为 0，自然停止。
    val atTop by remember { derivedStateOf { listState.layoutInfo.visibleItemsInfo.isNotEmpty() && listState.firstVisibleItemIndex == 0 } }
    val moreBelow by remember { derivedStateOf { listState.canScrollForward } }
    LaunchedEffect(atTop, moreBelow, following, state.canLoadOlder, state.loadingOlder, state.units.size) {
        if (loadOlderNow(atTop, state.units.isEmpty(), state.canLoadOlder, state.loadingOlder, following, moreBelow)) onLoadOlder()
    }

    // 跟到底。触发看「最后一个单元的 key + 内容长度」而不是 `units.size`：流式期间数量不变，
    // 而往顶部插历史会改 size。滚到最后一个单元的末尾（一条很长的回答也看得到它最新那几行），偏移交给列表自己夹到底。
    // 视口高度也在 key 里：键盘弹起把消息区压矮时，贴着底的照样看得到最新那几行。
    // 活卡逐字长在正文尾巴上：它的正文（一串块）也在 key 里，贴着底时跟着它长。
    val lastUnit = state.units.lastOrNull()
    val liveLength = state.live.sumOf { c -> c.body.hashCode() + 1 }
    val total = state.stream.size + state.live.size
    val viewport by remember { derivedStateOf { listState.layoutInfo.viewportSize.height } }

    // 从一处命中打开：落点那张卡出来了 ⇒ 滚到它、不跟到底（人滚到底才又跟）；落点出来之前也不跟到底。
    var landed by remember { mutableStateOf<String?>(null) }
    // 落点收在折着的那一段里：会话先展开那一段（流里才有它），这里等它出现在流里再滚。
    LaunchedEffect(state.landing, state.landing?.let { l -> state.stream.any { it.key == l } } == true) {
        val key = state.landing ?: return@LaunchedEffect
        val i = state.stream.indexOfFirst { it.key == key }
        if (i < 0) return@LaunchedEffect
        following = false
        landed = key
        listState.scrollToItem(i)
    }
    val settled = state.landing == null || landed != null
    LaunchedEffect(lastUnit?.key, lastUnit?.searchableText()?.length, liveLength, viewport) {
        if (following && total > 0 && settled) listState.scrollToItem(total - 1, Int.MAX_VALUE)
    }

    Column(modifier.fillMaxWidth()) {
        HistoryStatusBar(state)

        NewContentBox(Modifier.weight(1f), ChatNewContent.Tail(lastUnit?.key, lastUnit?.searchableText()?.length ?: 0, liveLength), followState, toBottom = { listState.scrollToItem((total - 1).coerceAtLeast(0), Int.MAX_VALUE) }) {
            ClaudeReadingPane(
                items = state.stream,
                modifier = Modifier.fillMaxSize().testTag(ChatTestTags.PANE),
                listState = listState,
                // 落点那张卡：描边，折着的展开。
                matchedKeys = setOfNotNull(state.landing),
                // 不传的话「复制代码」按钮照样渲染但点了没反应。
                onCopyCode = { clipboard.setText(AnnotatedString(it)) },
                trailer = { liveCards(state.live) },
                stepBadge = { id -> awaiting?.takeIf { it.call == id }?.text },
                stepWait = state::waitOf,
                retry = state::retryOf,
                errorNext = state::errorNextOf,
                notice = state::noticeOf,
                process = { ProcessRow(it, process) },
                branch = onBranch,
                said = hooks,
            )
        }

        state.failure?.let { FailedLine(it) }
    }
}

/** 会话那一层的失败（起不来 · 读不出记录 · 等不到报到）：标题 · 那一句上屏，原话进［复制详情］，同桌面那张卡。 */
@Composable
private fun FailedLine(f: SessionFailure) {
    val lines = failedLines(f)
    Column(Modifier.padding(horizontal = 16.dp, vertical = 4.dp)) {
        ErrorLine(lines)
        CopyDetailButton(lines, f.detail)
    }
}

/**
 * 正文那一格 ＋ 浮在它底边正中的「↓ 新内容」：流尾 [tail] 或贴不贴底 [follow] 每变一次照 [ChatNewContent.shown] 判亮不亮；
 * 只亮一颗，不替人滚。点了恢复跟随、[toBottom]。
 */
@Composable
private fun NewContentBox(
    modifier: Modifier,
    tail: ChatNewContent.Tail,
    follow: MutableState<Boolean>,
    toBottom: suspend () -> Unit,
    content: @Composable () -> Unit,
) {
    var lit by remember { mutableStateOf(false) }
    var seen by remember { mutableStateOf<ChatNewContent.Tail?>(null) }
    LaunchedEffect(tail, follow.value) {
        lit = ChatNewContent.shown(lit, seen, tail, follow.value)
        seen = tail
    }
    val scope = rememberCoroutineScope()
    Box(modifier) {
        content()
        if (lit) {
            NewContentButton(Modifier.align(Alignment.BottomCenter)) {
                follow.value = true
                lit = false
                scope.launch { toBottom() }
            }
        }
    }
}

/** 浮在正文底边正中的那一颗（同桌面会话查看器那一颗，不带数）。 */
@Composable
private fun NewContentButton(
    modifier: Modifier,
    onClick: () -> Unit,
) {
    val tokens = LocalAppTokens.current
    SecondaryButton(
        onClick = onClick,
        modifier =
            modifier
                .padding(bottom = tokens.spacing.sm)
                .clip(RoundedCornerShape(tokens.radius.xl))
                .background(tokens.bg2)
                .testTag(ChatTestTags.NEW_CONTENT),
    ) {
        PhIcon(Ph.ArrowDown, contentDescription = null, size = Touch.iconInline)
        Text(copyText("sessionViewer.stream.newContent"))
    }
}

/** 会话那一层失败上屏的那几行：标题（那台分了才有）一行 · 那一句一行，都照原样。 */
internal fun failedLines(f: SessionFailure): String = listOfNotNull(f.title, f.said).joinToString("\n")

/**
 * 读没成：核心写好的那一句原样一行，第二行：正文只来自缓存、还没对齐上（[stale]）⇒「下面是上次读到的」（上滑不重做对齐，不说重试）；
 * 别的（往上翻没读成）⇒「上滑重试」。
 */
internal fun historyErrorLines(
    why: String,
    stale: Boolean = false,
): List<String> = listOf(why, if (stale) copyText("board.stale.line") else copyText("mobChat.history.retry"))

/** 顶上读没成那两行（没读没成 ⇒ `null`）：往上翻没读成的照说上滑重试（再上滑真会再读），哪怕正文是缓存。 */
internal fun historyLines(state: ChatUiState): List<String>? = state.historyError?.let { historyErrorLines(it, state.stale && !state.olderFailed) }

/**
 * 顶部状态条：正在载 / 已到最早 / 失败，三态互斥。到顶必须说出来，否则用户会以为卡了。
 * 记录文件不见了 / 从头重读过 ⇒ 上面另有一行，那台写好的那一句原样（会话簿那一格）。
 */
@Composable
private fun HistoryStatusBar(state: ChatUiState) {
    val base = Modifier.fillMaxWidth().padding(8.dp)
    state.fileNotice?.let { Text(it, modifier = base) }
    when {
        state.historyError != null ->
            Text(
                historyLines(state).orEmpty().joinToString("\n"),
                modifier = base.testTag(ChatTestTags.HISTORY_ERROR),
            )

        state.loadingOlder ->
            Text(copyText("tabStreamView.sentinel.loading"), modifier = base.testTag(ChatTestTags.LOADING_OLDER))

        // 只有读着一条会话才谈得上「到顶」；新建会话不出这一条。
        state.sid != null && !state.canLoadOlder && state.units.isNotEmpty() ->
            Text(copyText("mobChat.history.oldest"), modifier = base.testTag(ChatTestTags.NO_MORE_HISTORY))
    }
}

/**
 * 该不该现在去载更早的一段：到顶了（或尾段里一条进界面的都没有）、允许载、没在载，
 * 而且不是「还贴着底、底下还有没滚到的」那一刻 —— 打开一条长会话时列表先排在尾段的顶上、紧接着才滚到底，
 * 那一瞬间的「到顶」不是人翻上去的，在那时载会把更早的整份插进来、人落在中间。内容不满一屏（底下没有了）照样载，先把一屏填满。
 */
internal fun loadOlderNow(
    atTop: Boolean,
    empty: Boolean,
    canLoadOlder: Boolean,
    loadingOlder: Boolean,
    following: Boolean,
    moreBelow: Boolean,
): Boolean = canLoadOlder && !loadingOlder && (empty || (atTop && !(following && moreBelow)))
