package com.ccmonitor.mobile.ui.sessions.history

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.DrawerValue
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.rememberDrawerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import com.ccmonitor.mobile.core.claude.link.FilesDeleteSession
import com.ccmonitor.mobile.core.claude.link.HiddenMove
import com.ccmonitor.mobile.core.claude.link.HistoryAnnotate
import com.ccmonitor.mobile.core.copy.copyText
import com.ccmonitor.mobile.core.data.repo.HostRepository
import com.ccmonitor.mobile.core.ui.feedback.AppSnackbarController
import com.ccmonitor.mobile.core.ui.feedback.LocalAppSnackbar
import com.ccmonitor.mobile.core.ui.feedback.Notice
import com.ccmonitor.mobile.core.ui.icon.Ph
import com.ccmonitor.mobile.core.ui.icon.PhIconButton
import com.ccmonitor.mobile.core.ui.theme.LocalAppTokens
import com.ccmonitor.mobile.core.wire.gen.Commands
import com.ccmonitor.mobile.core.wire.gen.FilesArchiveSessionReq
import com.ccmonitor.mobile.core.wire.gen.FilesUnarchiveSessionReq
import com.ccmonitor.mobile.core.wire.gen.RowArchive
import com.ccmonitor.mobile.link.Fetched
import com.ccmonitor.mobile.link.Problem
import com.ccmonitor.mobile.ssh.machineName
import com.ccmonitor.mobile.ui.common.HostLink
import com.ccmonitor.mobile.ui.common.conversationsHolder
import com.ccmonitor.mobile.ui.common.copyDetailBody
import com.ccmonitor.mobile.ui.common.rememberHostLink
import com.ccmonitor.mobile.ui.drawer.ChatDrawer
import com.ccmonitor.mobile.ui.drawer.DRAWER_OPEN_DESCRIPTION
import com.ccmonitor.mobile.ui.drawer.DrawerAction
import com.ccmonitor.mobile.ui.drawer.RecentEntry
import com.ccmonitor.mobile.ui.sessions.asks.NeedsEntry
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import org.koin.androidx.compose.koinViewModel
import org.koin.compose.koinInject
import org.koin.core.parameter.parametersOf

/**
 * 历史屏的入口（抽屉「历史」）：勾上的每台各建一条 SSH 持有（离屏放手），通了那台的常驻流就接上、问清单；几台并成一列交 [ChatsScreen]。
 * 顶栏：抽屉 · 历史 ·「需手动 n」（同聊天屏那一颗）· 🔍（换成搜索框，返回先收框）· 漏斗（有筛选生效时强调色）。手指在滚时列表冻住，松手换最新的。
 */
@Composable
fun ChatsRoute(
    hostId: String,
    onOpen: (hostId: String, sessionId: String) -> Unit,
    onOpenAt: (hostId: String, sessionId: String, at: Long, tool: String?) -> Unit,
    onNewInDir: (hostId: String, cwd: String) -> Unit,
    onDrawerAction: (DrawerAction) -> Unit,
    onEditHost: (hostId: String) -> Unit,
    /** 顶栏「需手动 n」：需手动屏。 */
    onOpenOverview: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val board: ChatsBoard = koinViewModel(key = "chats-$hostId") { parametersOf(hostId) }
    val ui by board.ui.collectAsStateWithLifecycle()
    val checked by board.checked.collectAsStateWithLifecycle()
    val attempts = remember { mutableStateMapOf<String, Int>() }
    val links = remember { mutableStateMapOf<String, HostLink>() }
    HoldLinks(checked.map { it.hostId }, attempts, links, ::conversationsHolder, board::ssh)
    val drawerState = rememberDrawerState(DrawerValue.Closed)
    val scope = rememberCoroutineScope()
    val listState = rememberLazyListState()
    LaunchedEffect(listState.isScrollInProgress) { if (listState.isScrollInProgress) board.hold() else board.release() }
    var filtering by remember { mutableStateOf(false) }
    var searching by rememberSaveable { mutableStateOf(false) }
    var typed by rememberSaveable { mutableStateOf("") }
    KeepChatsLook(board, typed.takeIf { searching })
    val closeSearch = {
        searching = false
        typed = ""
        board.query(null)
    }
    BackHandler(enabled = searching, onBack = closeSearch)
    var menuFor by remember { mutableStateOf<ChatRow?>(null) }
    if (filtering) FilterSheet(ui, board::filters, onDismiss = { filtering = false })
    menuFor?.let { r -> RowSheets(board, r, scope, onNewInDir, onDismiss = { menuFor = null }) }
    val act =
        ChatsActions(
            open = onOpen,
            openAt = onOpenAt,
            menu = { menuFor = it },
            retry = { b -> retryHost(board::chats, links, attempts, b) },
            deploy = { id -> board.chats(id)?.deploy?.invoke() },
            filters = board::filters,
            newInDir = onNewInDir,
            searchContent = board::searchContent,
            editHost = onEditHost,
            toggleForks = board::toggleForks,
        )
    ChatDrawer(hostId, { recentEntries(rememberRecent(hostId, links[hostId] is HostLink.Ready)) }, drawerState, onDrawerAction) {
        Scaffold(
            modifier = modifier,
            topBar = {
                if (searching) {
                    SearchBar(typed, onType = {
                        typed = it
                        board.query(it)
                    }, onClose = closeSearch)
                } else {
                    ChatsTopBar(ui.filters.active, onSearch = { searching = true }, onFilter = { filtering = true }, onOpenDrawer = { scope.launch { drawerState.open() } }, onNeeds = onOpenOverview)
                }
            },
        ) { inner -> ChatsScreen(ui, act, listState, Modifier.fillMaxSize().padding(inner)) }
    }
}

/**
 * 屏上的每台各建一条 SSH 持有（离屏放手）；连上的那一条记进 [links]、交给屏的板接常驻流（[onLink]）。历史屏 · 会话栏屏同一种持法，
 * 持有者名各屏各一个（[holder]）：两屏在过场里同时在场时，退场那一屏放手不放掉进场那一屏的。
 */
@Composable
internal fun HoldLinks(
    hostIds: List<String>,
    attempts: Map<String, Int>,
    links: MutableMap<String, HostLink>,
    holder: (hostId: String) -> String,
    onLink: (String, HostLink) -> Unit,
) {
    for (id in hostIds) {
        key(id) {
            val link by rememberHostLink(id, holder(id), attempt = attempts[id] ?: 0)
            LaunchedEffect(link) {
                links[id] = link
                onLink(id, link)
            }
        }
    }
}

/**
 * 长按一行：抽屉（[RowMenu]）· 改标题框 · 删除确认框。交那台的那一问在屏的协程 [scope] 里跑，结果出在应用根部的反馈里。
 * 抽屉点了要弹框的那一项先关抽屉、留住那一行，框关了才算收完（[onDismiss]）。
 */
@Composable
private fun RowSheets(
    board: ChatsBoard,
    r: ChatRow,
    /** 屏的协程（抽屉关了照跑完）。 */
    scope: CoroutineScope,
    onNewInDir: (hostId: String, cwd: String) -> Unit,
    onDismiss: () -> Unit,
) {
    val snackbar = LocalAppSnackbar.current
    var dialog by remember(r) { mutableStateOf<RowDialog?>(null) }
    val on = { job: suspend (HostChats) -> Unit -> scope.launch { board.chats(r.hostId)?.let { job(it) } } }
    when (dialog) {
        null -> {
            val ops =
                MenuOps(
                    star = { on { annotate(it, snackbar, HistoryAnnotate.star(r.sessionId, !r.starred), copyText("history.star.failed")) } },
                    rename = { dialog = RowDialog.RENAME },
                    hide = { on { toggleHidden(it, snackbar, r, board.ui.value) } },
                    newInDir = { onNewInDir(r.hostId, r.projectPath) },
                    delete = { dialog = RowDialog.DELETE },
                    archive = { r.archive?.let { a -> on { archive(it, snackbar, r.sessionId, a) } } },
                )
            // 点了要弹框的那一项：抽屉照关（ActionSheet 点完就关），可那一行留着给框用。
            RowMenu(r, ops, onDismiss = { if (dialog == null) onDismiss() })
        }
        RowDialog.RENAME ->
            RenameDialog(r.label, onDismiss = onDismiss) { title ->
                on { annotate(it, snackbar, HistoryAnnotate.rename(r.sessionId, title), copyText("history.rename.failed"), done = copyText("history.rename.done")) }
            }
        RowDialog.DELETE ->
            DeleteDialog(r, onDismiss = onDismiss) {
                on { deleteSession(it, snackbar, r) }
            }
    }
}

/** 长按之后弹的那个框。 */
private enum class RowDialog { RENAME, DELETE }

/** 一台的［重试］/［重新连接］：SSH 那层接不上 ⇒ 整条重建；否则交那台（断着重接、通着重问）。[chats] 取屏上那台的那一份。 */
internal fun retryHost(
    chats: (String) -> HostChats?,
    links: Map<String, HostLink>,
    attempts: MutableMap<String, Int>,
    b: HostBar,
) {
    if (links[b.hostId] is HostLink.Failed) attempts[b.hostId] = (attempts[b.hostId] ?: 0) + 1 else chats(b.hostId)?.retry()
}

/**
 * 归档 · 取消归档交那台（照行上那一格的 `archived` 选哪一条，同桌面历史页）；成了重问清单，没成照那一格写好的那一句 ＋ 那台的原话。
 */
private suspend fun archive(
    chats: HostChats,
    snackbar: AppSnackbarController,
    sid: String,
    a: RowArchive,
) {
    val r =
        if (a.archived) {
            chats.call(Commands.FilesUnarchiveSession.NAME, Commands.FilesUnarchiveSession.args(FilesUnarchiveSessionReq(sid))) { }
        } else {
            chats.call(Commands.FilesArchiveSession.NAME, Commands.FilesArchiveSession.args(FilesArchiveSessionReq(sid))) { }
        }
    when (r) {
        is Fetched.Got -> chats.fetch()
        is Fetched.Failed -> sayMissed(chats, snackbar, r, a.failed)
        Fetched.Loading -> Unit
    }
}

/**
 * 长按菜单「隐藏 / 取消隐藏」：进 · 出隐藏组（`sessions-batch move`，与桌面历史同一个口；写哪一格那台定），组取自屏上合好的那一份（[ChatsUi.hiddenGroup]），
 * 还没读到 ⇒ 不交、照实说组那一份没读全的那几句。隐藏成了给撤销，撤销把回包里那几问原样交回去；取消隐藏不给撤销。撤销在应用根部的反馈里跑（这一屏关了也照做）。
 */
private suspend fun toggleHidden(
    chats: HostChats,
    snackbar: AppSnackbarController,
    row: ChatRow,
    ui: ChatsUi,
) {
    val hiding = row.hidden == null
    val r =
        ui.hiddenGroup?.let { moveHidden(chats, HiddenMove.args(row.sessionId, hiding, it)) }
            ?: Fetched.Failed(Problem(ui.notices.joinToString("\n"), ""))
    when (r) {
        is Fetched.Got ->
            if (r.value.failed) {
                snackbar.show(r.value.said)
            } else if (hiding && r.value.undo.isNotEmpty()) {
                snackbar.showUndo(copyText("history.hide.done", "label" to row.label)) {
                    // 一问没成就停（出隐藏没成、后面那一问固定照做 ⇒ 又隐藏又固定）。
                    val left = r.value.undo.iterator()
                    var failed: Fetched.Failed? = null
                    while (failed == null && left.hasNext()) failed = moveHidden(chats, Commands.SessionsBatch.args(left.next())) as? Fetched.Failed
                    failed?.let { snackbar.show(Notice(it.problem.text, it.problem.detail)) }
                }
            }
        is Fetched.Failed -> sayMissed(chats, snackbar, r, copyText("history.hide.failed"))
        Fetched.Loading -> Unit
    }
}

/** 标星 · 改标题：交那台改那一格；成了重问清单（[done] 有就出一句），没成照那台那一句报。 */
private suspend fun annotate(
    chats: HostChats,
    snackbar: AppSnackbarController,
    args: Map<String, Any?>,
    failed: String,
    done: String? = null,
) {
    when (val r = chats.call(HistoryAnnotate.COMMAND, args, HistoryAnnotate::of)) {
        is Fetched.Got -> {
            chats.fetch()
            done?.let(snackbar::show)
        }
        is Fetched.Failed -> sayMissed(chats, snackbar, r, failed)
        Fetched.Loading -> Unit
    }
}

/** 删一条历史会话（那台删记录文件连同附属）；成了重问清单。 */
private suspend fun deleteSession(
    chats: HostChats,
    snackbar: AppSnackbarController,
    row: ChatRow,
) {
    when (val r = chats.call(FilesDeleteSession.COMMAND, FilesDeleteSession.args(row.sessionId)) { }) {
        is Fetched.Got -> {
            chats.fetch()
            snackbar.show(copyText("history.delete.done", "label" to row.label))
        }
        is Fetched.Failed -> sayMissed(chats, snackbar, r, copyText("history.delete.failed", "label" to row.label))
        Fetched.Loading -> Unit
    }
}

/**
 * 一笔写没成那一句：不知道那台做没做（[com.ccmonitor.mobile.link.Problem.unsure]）⇒ 只摆核心那一句（已说结果未知）、重问清单照那台画，
 * 不说「X 失败」；别的 ⇒ 「X 失败」＋ 详情。
 */
private fun sayMissed(
    chats: HostChats,
    snackbar: AppSnackbarController,
    r: Fetched.Failed,
    failed: String,
) {
    if (r.problem.unsure) {
        snackbar.show(Notice(r.problem.text, r.problem.detail))
        chats.fetch()
    } else {
        snackbar.show(Notice(failed, detailOf(r)))
    }
}

/** 那台那一句 ＋ 原话：核心拼（[copyDetailBody]）；原话空 ⇒ 只那一句。 */
private fun detailOf(f: Fetched.Failed): String = copyDetailBody(f.problem.text, f.problem.detail) ?: f.problem.text

private suspend fun moveHidden(
    chats: HostChats,
    args: Map<String, Any?>,
) = chats.call(HiddenMove.COMMAND, args, Commands.SessionsBatch::reply).also { if (it is Fetched.Got) chats.fetch() }

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun ChatsTopBar(
    filtered: Boolean,
    onSearch: () -> Unit,
    onFilter: () -> Unit,
    onOpenDrawer: () -> Unit,
    onNeeds: () -> Unit,
) {
    TopAppBar(
        actions = {
            // 同聊天屏那一颗（同一个数 · 同一个去处 · 0 件不画）。
            NeedsEntry(onNeeds)
            PhIconButton(Ph.MagnifyingGlass, copyText("mobChats.search.open"), onClick = onSearch, tint = MaterialTheme.colorScheme.onSurfaceVariant)
            PhIconButton(Ph.Funnel, copyText("history.page.filter"), onClick = onFilter, tint = if (filtered) LocalAppTokens.current.accent else MaterialTheme.colorScheme.onSurfaceVariant)
        },
        navigationIcon = { PhIconButton(Ph.List, DRAWER_OPEN_DESCRIPTION, onClick = onOpenDrawer, tint = MaterialTheme.colorScheme.onSurfaceVariant) },
        title = { Text(copyText("main.cmd.openHistory"), style = MaterialTheme.typography.titleMedium) },
        colors = TopAppBarDefaults.topAppBarColors(containerColor = LocalAppTokens.current.bg2, scrolledContainerColor = LocalAppTokens.current.bg2),
    )
}

/** 搜索框顶栏：← 收起（同返回）· 框（边打边搜标题）。 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun SearchBar(
    text: String,
    onType: (String) -> Unit,
    onClose: () -> Unit,
) {
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { focus.requestFocus() }
    TopAppBar(
        navigationIcon = { PhIconButton(Ph.ArrowLeft, copyText("mobKit.act.back"), onClick = onClose, tint = MaterialTheme.colorScheme.onSurfaceVariant) },
        title = {
            TextField(
                value = text,
                onValueChange = onType,
                placeholder = { Text(copyText("mobChats.search.placeholder")) },
                singleLine = true,
                colors =
                    TextFieldDefaults.colors(
                        focusedContainerColor = Color.Transparent,
                        unfocusedContainerColor = Color.Transparent,
                        focusedIndicatorColor = Color.Transparent,
                        unfocusedIndicatorColor = Color.Transparent,
                    ),
                modifier = Modifier.fillMaxWidth().focusRequester(focus).testTag(ChatsTags.SEARCH),
            )
        },
        colors = TopAppBarDefaults.topAppBarColors(containerColor = LocalAppTokens.current.bg2, scrolledContainerColor = LocalAppTokens.current.bg2),
    )
}

/** 抽屉「最近」：这台一份清单（没筛选），隐藏的不列。 */
class RecentChats(
    make: (CoroutineScope) -> HostChats,
) : ViewModel() {
    private val chats = make(viewModelScope)

    /** `null` ＝ 还没拿到；拿到后是清单最前面那些行（核心已按最后活动排好）。 */
    val recent: StateFlow<List<ChatRow>?> =
        chats.state
            .map { s -> hostPart(s).takeIf { !it.loading }?.rows?.filter { it.hidden == null } }
            .stateIn(viewModelScope, SharingStarted.Eagerly, null)
}

/**
 * 抽屉「最近」。
 *
 * @param linkReady 这台的 SSH 连接通了没有。没通 ⇒ `null`。
 */
@Composable
fun rememberRecent(
    hostId: String,
    linkReady: Boolean,
): List<ChatRow>? {
    val hosts = koinInject<HostRepository>()
    val machine by produceState<String?>(null, hostId) { value = hosts.machineName(hostId) }
    val name = machine
    if (!linkReady || name == null) return null
    val vm: RecentChats = koinViewModel(key = "recent-$hostId") { parametersOf(hostId, name) }
    return vm.recent.collectAsStateWithLifecycle().value
}

/**
 * 「最近」列什么。数据与「会话」那一屏同一个来源（核心 `history-list`，已按最后活动排好，这里不重排）。
 *
 * @return null = 整段不出（列表还没拿到，或拿到了一条都没有）。
 */
fun recentEntries(history: List<ChatRow>?): List<RecentEntry>? =
    history
        ?.map { RecentEntry(it.sessionId, it.label) }
        ?.takeIf { it.isNotEmpty() }
