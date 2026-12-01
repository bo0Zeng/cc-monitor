package com.ccmonitor.mobile.ui.sessions.record

import android.util.Base64
import androidx.compose.runtime.Composable
import androidx.compose.runtime.staticCompositionLocalOf
import com.ccmonitor.mobile.cache.ChatCache
import com.ccmonitor.mobile.core.claude.link.ComposeHintAsk
import com.ccmonitor.mobile.core.claude.link.CoreLink
import com.ccmonitor.mobile.core.claude.link.HistoryImage
import com.ccmonitor.mobile.core.claude.link.HistoryLines
import com.ccmonitor.mobile.core.claude.link.ProseHl
import com.ccmonitor.mobile.core.claude.link.Reply
import com.ccmonitor.mobile.core.claude.link.SessionArrive
import com.ccmonitor.mobile.core.claude.link.SessionInterrupt
import com.ccmonitor.mobile.core.claude.link.SessionOpen
import com.ccmonitor.mobile.core.claude.link.SessionWatch
import com.ccmonitor.mobile.core.claude.link.TerminalInput
import com.ccmonitor.mobile.core.claude.link.canStop
import com.ccmonitor.mobile.core.claude.link.face
import com.ccmonitor.mobile.core.claude.link.fileNotice
import com.ccmonitor.mobile.core.claude.link.generation
import com.ccmonitor.mobile.core.claude.link.seen
import com.ccmonitor.mobile.core.claude.model.DeliveryState
import com.ccmonitor.mobile.core.claude.model.RecordUnits
import com.ccmonitor.mobile.core.claude.model.RenderUnit
import com.ccmonitor.mobile.core.claude.model.SaidImage
import com.ccmonitor.mobile.core.claude.model.StreamItem
import com.ccmonitor.mobile.core.copy.copyText
import com.ccmonitor.mobile.core.data.db.Draft
import com.ccmonitor.mobile.core.wire.gen.AgentPick
import com.ccmonitor.mobile.core.wire.gen.ArriveEnd
import com.ccmonitor.mobile.core.wire.gen.CanView
import com.ccmonitor.mobile.core.wire.gen.Changed
import com.ccmonitor.mobile.core.wire.gen.Commands
import com.ccmonitor.mobile.core.wire.gen.ComposeHint
import com.ccmonitor.mobile.core.wire.gen.Doc
import com.ccmonitor.mobile.core.wire.gen.FactsReply
import com.ccmonitor.mobile.core.wire.gen.HlCode
import com.ccmonitor.mobile.core.wire.gen.LineRecord
import com.ccmonitor.mobile.core.wire.gen.LinkLine
import com.ccmonitor.mobile.core.wire.gen.LiveCardNow
import com.ccmonitor.mobile.core.wire.gen.MdAs
import com.ccmonitor.mobile.core.wire.gen.MdDocReq
import com.ccmonitor.mobile.core.wire.gen.RecordCell
import com.ccmonitor.mobile.core.wire.gen.SegHl
import com.ccmonitor.mobile.core.wire.gen.SentAct
import com.ccmonitor.mobile.core.wire.gen.SessionCommands
import com.ccmonitor.mobile.core.wire.gen.SessionFace
import com.ccmonitor.mobile.core.wire.gen.TurnRow
import com.ccmonitor.mobile.link.INPUT_MS
import com.ccmonitor.mobile.link.Problem
import com.ccmonitor.mobile.link.problem
import com.ccmonitor.mobile.link.unreadableReply
import com.ccmonitor.mobile.ui.claude.ChatHead
import com.ccmonitor.mobile.ui.nav.FeatureApi
import com.ccmonitor.mobile.ui.sessions.launch.NewSessionPicker
import com.ccmonitor.mobile.ui.sessions.record.attach.AttachTray
import com.ccmonitor.mobile.ui.sessions.record.attach.handOver
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.cancel
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.emptyFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.onSubscription
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import java.util.UUID

/** 撤回的那一句回输入框：[n] 每次递增，同一句撤两次也各填一次。 */
data class Recall(
    val text: String,
    val n: Long,
)

/** 聊天面的一帧 UI 状态。 */
data class ChatUiState(
    /** 记录（回执到了的那几句不另画：在名单那一排 · 记录里）。 */
    val units: List<RenderUnit> = emptyList(),
    /** 输入框上方那一排：交出去了、会话那台还没回执的那几句（那一句此刻的样子 · 撤）。 */
    val outbox: List<OutboxLine> = emptyList(),
    /** ［撤回］撤掉的那一句：字回到输入框（框里已有字 ⇒ 另起一行接在后面）；每撤一次换一份（[Recall.n]）。 */
    val recall: Recall? = null,
    /** 输入框上方那一排的名单：会话那台那份输入队（哪一端投的都在；自己的回执到了就只在这里）· 每条可撤。 */
    val queue: List<QueueLine> = emptyList(),
    /** 会话那台断着时那台离线那一句（[CoreLink.offline]）；没断 ⇒ `null`：那一排照它淡着、说名单是上次所知。 */
    val offline: String? = null,
    /** 这条会话此刻在跑（那台给的脸上在干什么是 `working`）：右端是 ■。 */
    val running: Boolean = false,
    /** 会话那一层的失败（起不来 · 读不出记录 · 等不到报到）那一格；`null` ＝ 没有。 */
    val failure: SessionFailure? = null,
    /** 这条会话的记录文件最近怎么了（不见了 · 从头重读过），那台写好的那一句（会话簿那一格）；没说过 ⇒ `null`。 */
    val fileNotice: String? = null,
    val canLoadOlder: Boolean = false,
    val loadingOlder: Boolean = false,
    /** 往上翻没读成的那一句（不崩页面、再上滑一次重试）。 */
    val historyError: String? = null,
    /** 正文只来自本地缓存、还没跟那台对齐上（上缓存那一下置，对齐成了清）：读没成时那一行说「下面是上次读到的」。 */
    val stale: Boolean = false,
    /** [historyError] 是往上翻那一问没读成的（再上滑会再读）；对齐那一下没成 ⇒ 假。 */
    val olderFailed: Boolean = false,
    /** 已经起成、认出来的那条会话；新建会话发第一条之前是 `null`。 */
    val sid: String? = null,
    /** 这条会话主运行此刻的活卡（核心折好的整份照画；记录到了那台撤卡）。 */
    val live: List<LiveCardNow> = emptyList(),
    /** 模型 chip。 */
    val model: SwitchChip = SwitchChip(),
    /** 权限档 chip。 */
    val permission: SwitchChip = SwitchChip(),
    /** chip 上方那一行（换的结局没成）：那台写好的那一句；`null` ＝ 不画。 */
    val note: String? = null,
    /** 输入框照脸上 `can.say` 的样子（[sayLook]）；`null` ＝ 照常。 */
    val say: SayLook? = null,
    /** 顶栏「终端」那一颗照的那一格（脸上「看它的终端」`can.view`：手机拉不了窗，只看）；流上还没有它的脸 ⇒ `null`（照画、灰着）。 */
    val terminal: CanView? = null,
    /** 两个 chip 抽屉里列的（那台那一家给的）；还没问 ⇒ `null`。 */
    val picks: Picks? = null,
    /** ［+］面板里的命令与 Skill（那台给的这条会话那一份）。 */
    val commands: CommandsView = CommandsView.Idle,
    /** 新建会话还没发第一条（或起不来、回到草稿）：选项那两排 chip 在。 */
    val drafting: Boolean = false,
    /** 叫这条会话什么（那台定的：会话簿那一格，状态帧来了就换）；簿里还没有它 ⇒ `null`。 */
    val label: String? = null,
    /** 顶栏那一行：会话簿那一条那台写好的整行标题（`title`）；簿里还没有它 ⇒ `null`。 */
    val title: String? = null,
    /** 会话簿里这一条此刻的脸（顶栏第二行的点与那一句，[headLine]）；簿里还没有它 ⇒ `null`。 */
    val face: SessionFace? = null,
    /** 那台这条会话最近一份会话事实（每读进一批记录再问一次）；还没问到 ⇒ `null`。 */
    val facts: FactsReply? = null,
    /** 上次没发的草稿（本地存的）：输入框还空着时填进去；没有 ⇒ `null`。 */
    val draft: String? = null,
    /** 编辑已发的那几句改到一半的字（记录里那一句的 uuid ⇒ 字，本地存的）：再长按编辑那一句时填进去。 */
    val editDrafts: Map<String, String> = emptyMap(),
    /** 编辑已发的那几句里上一版还撤着的那几句的 uuid：撤着时［回退并发送］灰着。 */
    val editHeld: Set<String> = emptySet(),
    /** 编辑已发的那几句里上一版送没送进说不清的那几句的 uuid：［回退并发送］灰着、照 `beQueue.said.unclear` 说，撤掉它才解开。 */
    val editUnclear: Set<String> = emptySet(),
    /** 那台成品写的上一版还撤着那一句（`rewindHeld`）：［回退并发送］灰着时抽屉里照摆；核心还没交过那台的成品 ⇒ `null`（只灰着）。 */
    val rewindHeld: String? = null,
    /** 从一处命中打开的落点（那张卡的 key：滚到它、折着就展开）；不是从命中打开的 · 那张卡还没读到 ⇒ `null`。 */
    val landing: String? = null,
    /** 流里画的那几项：[units] 照那台 `history-turns` 的分段折好（[ChatTurns]）；分段还没问到 · 问不到 ⇒ 逐条摊开。 */
    val stream: List<StreamItem> = emptyList(),
    /** 插件附在各行上的格（读页 · 缓存 · 补缺时那台带来的；实时行没有）：记录 id ⇒ 那一行的格，卡上的格口照它摆。 */
    val cells: Map<String, List<RecordCell>> = emptyMap(),
) {
    /** 这条会话的工作目录（在它里面点「新建会话」⇒ 新的那张用它）：只照会话事实的项目目录；还没问到 ⇒ `null`。 */
    val cwd: String? get() = facts?.projectDir
}

/**
 * 一颗「换」的 chip：模型 · 权限档。字只写那台读回来的；判「此刻能不能换」也归那台（它拒了就照它那句说），
 * 界面只管「正在换」这一态（两颗都不可点、换的那颗原位转圈）。
 */
data class SwitchChip(
    /** 那台读回来的显示字；还没读回过 ⇒ `null`（chip 写这颗是什么）。 */
    val text: String? = null,
    /** 上一次换成了的那一项（原值）：抽屉里勾它。 */
    val value: String? = null,
    /** 正在换成的那一项（写它的字、转圈）；不在换 ⇒ `null`。 */
    val pending: AgentPick? = null,
    /** 此刻不能换：那台写好的那一句（会话帧的 `switch`；那台离线 ⇒ 离线那一句）；能换 ⇒ `null`。 */
    val blocked: String? = null,
)

/** 两个 chip 抽屉里列的：那台 `session-open-facts` 给这条会话那一家的模型与权限档；问不到 ⇒ [error] 是那一句。 */
data class Picks(
    val models: List<AgentPick> = emptyList(),
    val modes: List<AgentPick> = emptyList(),
    /** 模型抽屉第一项「默认」（那台给的值与字）；那一家没有 ⇒ `null`。 */
    val modelDefault: AgentPick? = null,
    /** 模型抽屉底那一行灰字（那台写的）；没有 ⇒ `null`。 */
    val modelNote: String? = null,
    val error: String? = null,
)

/** ［+］面板里那份命令与 Skill 的清单此刻怎样。 */
sealed interface CommandsView {
    data object Idle : CommandsView

    data object Loading : CommandsView

    data class Ready(
        val list: SessionCommands,
    ) : CommandsView

    data class Failed(
        val why: String,
    ) : CommandsView
}

/** 聊天屏对着的是哪条会话。 */
sealed interface ChatTarget {
    /** 已有的那一条（从列表点进来）。 */
    data class Existing(
        val sid: String,
    ) : ChatTarget

    /** 新建会话：发第一条时请那台起。[ticket] 一个草稿一张。 */
    data class Draft(
        val ticket: String,
        /** 从哪进来的那个目录（在一条会话里点「新建会话」⇒ 那条的目录）；没有 ⇒ `null`（那台最近的第一个 · `~`，见 [NewSessionPicker]）。 */
        val cwd: String?,
    ) : ChatTarget
}

/**
 * 一条会话的聊天状态。起会话、送字、正文都走那台的核心（[CoreLink]）：
 * - 新建会话：第一条按 ➤ ⇒ `session-open`（在那台 tmux 里起，桌面那一侧看得到、接得上），那一句随起交（`prompt`：那台作为启动参数交给 agent，
 *   作为启动参数交，送没送到看回包）；那台没交（回包没有 `prompt`）⇒ 等它报到（会话表里那个目录新出现的一条）再投进它的输入队（同送字）。
 *   新起的会话记录要等第一句进去才落盘 ⇒ 读正文之前先等那台推来它的记录路径（[freshPath]）。
 * - 送字：投进那条会话的输入队（`session-queue-put`，编号去重，回执才算出去，见 [ChatOutbox]）；停：`session-interrupt`（不进队、不靠持有输入，没成照那台那一句）。
 * - 正文：`history-tail` ＋ `history-read` 读最后一屏，之后跟流上这条会话的 `line` 帧；往上翻再读上一段（读到哪 · 怎么读归 [ChatRecord]）。记录 ⇒ 渲染单元见 [RecordUnits]。
 *   从搜内容的一处命中打开（[jump]）⇒ 先读命中那一页，再往下读到尾、尾段就从命中那一行起，之后同上。
 * - 在屏上（[visible]）才进这台的 `stream-watch` 名单；进名单 · 断线重接之后，`[已有, seq)` 那一段按行号用 `history-lines` 补上
 *   （`from[]` 给的 seq，或来了一行比已有的新、中间缺着），缺得多就整份重读最后一屏；重叠处按行号去重。
 * 手机这边只记「送出去、记录里还没出现」的那几句；记录里出现了同一句人话 ⇒ 那一句的标消失。
 * - 附件：输入框上方那一排（[attach]，`attachOf` 造，给它这条会话的作用域与 sid；不给 ⇒ 没有那一排）只给已有的那条
 *   （落附件要 sid 认工作目录，起会话那一问还不收附件）。➤ 照 [handOver]：全落好了才发，编号随那一句交、重发照带。
 *
 * 它不是 `ViewModel`：持有者是应用级的 [ChatController]，离开聊天屏照样跟着。
 */
class ChatSession(
    private val link: CoreLink,
    /** 这台的 `stream-watch` 名单：在屏上时才看这一条（不在名单里的会话，它的行不上流）。 */
    private val watch: SessionWatch,
    target: ChatTarget,
    /** 这台在手机上的名字（「{machine} 无应答」那几句）。 */
    private val machine: String,
    private val scope: CoroutineScope,
    private val arrivalMs: Long = ARRIVAL_MS,
    /** 这台的本地缓存（记录页 · 续点 · 待发 · 草稿）：先上它、再跟那台对齐。 */
    private val cache: ChatCache = ChatCache.None,
    attachOf: ((CoroutineScope, () -> String?) -> AttachTray)? = null,
    /** 那台推来的 `changed` 帧（这一条会话的输入队名单从这里来）。 */
    private val queueMoved: Flow<Changed> = emptyFlow(),
) {
    private val _state = MutableStateFlow(ChatUiState(sid = (target as? ChatTarget.Existing)?.sid, drafting = target is ChatTarget.Draft))
    val state: StateFlow<ChatUiState> = _state.asStateFlow()

    private val draft = target as? ChatTarget.Draft
    private val chips = ChatChips(link, machine, scope, _state, { record.path }) { sid }
    val attach: AttachTray? = attachOf?.takeIf { draft == null }?.invoke(scope) { sid }

    /** 新建会话那一张的选项（机器以外的那几样：agent · 账号 · 轮换 · 目录）；已有的那条 ⇒ `null`。 */
    val picker: NewSessionPicker? = draft?.let { NewSessionPicker(link, machine, it.cwd, scope) }
    private val body = RecordUnits()

    /** 读正文的那几问；没成的那一句照 [readFailed] 上屏。 */
    private val reads = ChatReads(link, machine) { readFailed(it) }

    private val box = ChatOutbox(link, machine, scope, cache, attach, { sid }) { publish() }

    /** 这条会话的输入队（会话那台那一份）：名单说已送的那几句离开待发（编辑的那一句照回执到了删编辑草稿）。 */
    private val queue = ChatQueue(link, scope, sent = { ids -> box.wentIn(ids).forEach(edits::landed) }) { publish() }
    private val outgoing get() = box.lines
    private val lock = Mutex()

    @Volatile private var sid: String? = (target as? ChatTarget.Existing)?.sid

    /** 存草稿那一下（停手一会儿才存）：发出去之前先撤掉，免得删了的草稿又被写回来。 */
    private var draftSave: Job? = null

    /** 在屏上 ⇒ 这一条在名单里（[holding]）。sid 还没有（新建会话起好之前）⇒ 起好再进。 */
    @Volatile private var shown = false
    private var holding: AutoCloseable? = null

    private var follow: Job? = null
    private var starting: Job? = null

    /** 过程怎么分段（那台 `history-turns`）· 点开着的那几段。 */
    private val folds = ChatTurns(link)

    /** 主线外清单（Esc 回退掉的那几条，那台 `history-branch` · `session_branch`）· 点开着的那几个回退框。 */
    private val branch = ChatBranch(link, watch)

    /** 正文跟读（读到哪 · 读最后一屏 · 补缺 · 往上翻 · 从命中读起）；排进了 ⇒ 分段重问。 */
    private val record =
        ChatRecord(
            link,
            machine,
            scope,
            lock,
            cache,
            reads,
            body,
            _state,
            { sid },
            took = folds::want,
            publishLocked = ::publishLocked,
            failSession = ::failSession,
            readFailed = ::readFailed,
            landed = { landingKey = it },
        )

    /** 开屏：先填上次没发的草稿；已有的那条先上缓存、再读最后一屏、跟上；新建会话什么都不问那台。 */
    fun open() {
        if (!draftAsked) {
            draftAsked = true
            scope.launch { cache.draft(draftKey())?.let { _state.value = _state.value.copy(draft = it) } }
            sid?.let { s -> scope.launch { edits.load(s) } }
        }
        attach?.open()
        if (!succeeding) {
            succeeding = true
            scope.launch { link.table.collect { t -> sid?.let { t.successors[it] }?.let { by -> succeed(by) } } }
            // 那台推来的输入队名单（这一条的）照画。
            queue.watch(queueMoved) { sid }
            // 那台离线那一句（连着 ⇒ 没有）：输入队那一排照它说是上次所知；上一版还撤着那一句不分连没连着，照那台成品取。
            scope.launch {
                combine(link.state, link.offline) { st, off -> off.takeIf { st is LinkLine.Down } to st?.machine?.rewindHeld }.collect { (off, rewind) ->
                    _state.value = _state.value.copy(offline = off, rewindHeld = rewind)
                    // 待发没回执 · 撤着断着那一行照那台成品的 heldSaid · withdrawHeld：成品换了跟着重画。
                    publish()
                }
            }
            // 输入队名单：接上的每一回问一次（核心那一格，断着时漏了的推送补上）。
            scope.launch { link.seen.collect { sid?.let { s -> queue.read(s) } } }
            // 每次接上那台：待发里还没回执的那几句照同一个编号再交一遍（那台按编号去重，只进一条）。
            // 照第几条流认接上（同 `PendingResend.watch`）：断了又马上换一条流接上时流上的值合并成 通着→通着，只看通没通会吞掉这次接上。
            scope.launch {
                var last: Long? = null
                link.state.collect { s ->
                    val epoch = (s as? LinkLine.Up)?.epoch
                    if (epoch != null && epoch != last) resend()
                    last = epoch
                }
            }
        }
        val s = sid ?: return
        if (follow == null) follow = scope.launch { attach(s) }
    }

    private var draftAsked = false
    private var succeeding = false

    /** 下一次挂上从哪一处读起（[jump] 交的命中那一行的字节起点）；`null` ⇒ 读最后一屏。 */
    @Volatile private var jumpAt: Long? = null

    /** 落点：命中那一页的第一张卡（[landingKey]）；落在一次工具调用的卡里 ⇒ 那张工具卡（[landingTool]，往上翻读到它那一行才有）。 */
    private var landingKey: String? = null
    private var landingTool: String? = null

    /** 视口贴着底（见 [follow]）：一开始是。 */
    @Volatile private var following = true

    /**
     * 从搜内容的一处命中打开：[offset] 是命中那条记录那一行的字节起点，[tool] 是它落在哪次工具调用的卡里（缺 ⇒ 它自己那张卡）。
     * 还没挂上 ⇒ 挂上时从那里读；已经挂着 ⇒ 撤掉重挂一次，从那里读（见 [jumpLocked]）。
     */
    fun jump(
        offset: Long,
        tool: String?,
    ) {
        val s = sid ?: return
        jumpAt = offset
        landingTool = tool
        landingKey = null
        following = false
        val old = follow ?: return
        old.cancel()
        attached = false
        syncHold()
        follow =
            scope.launch {
                old.join()
                attach(s)
            }
    }

    /**
     * 这条会话被顶替了（清空之后同一个进程另起一份记录，那台在离开那一帧的 `face.life.by` 里说是哪一条）⇒ 跟过去：换 sid、从新记录读起；
     * 旧的那条照旧在会话列表里（已结束）。
     */
    private suspend fun succeed(by: String) {
        lock.withLock {
            if (sid == by) return
            follow?.cancel()
            attached = false
            syncHold()
            sid = by
            record.reset()
            landingKey = null
            landingTool = null
            folds.forget(all = true)
            branch.forget()
            body.reset(emptyList())
            queue.reset()
            _state.value = _state.value.copy(sid = by, live = emptyList(), canLoadOlder = false, historyError = null, stale = false, failure = null)
            publishLocked()
            follow = scope.launch { attach(by, fresh = true) }
        }
    }

    /** 点一行过程：开 ⇄ 合。 */
    fun toggle(after: String) = underLock { folds.toggle(after) }

    /** 点一个回退框（[run] ＝ 那一段的段首条 id）：开 ⇄ 合。 */
    fun toggleBranch(run: String) = underLock { branch.toggle(run) }

    /** 「跳到第一处失败」：那一段展开（记成手动开），落点是那台指的那一步那张卡。 */
    fun jumpFail(after: String) =
        underLock {
            folds.failOf(body.units(), after)?.let {
                landingKey = it
                landingTool = null
                following = false
            }
        }

    private fun underLock(f: () -> Unit) {
        scope.launch {
            lock.withLock {
                f()
                publishLocked()
            }
        }
    }

    /** 草稿存在哪一格：这条会话；新建会话还没起成 ⇒ 新建会话那一张。 */
    private fun draftKey(): String = sid ?: Draft.NEW

    /** 输入框里的字变了：停手一会儿存下（空了 ⇒ 删）。 */
    fun editDraft(text: String) {
        draftSave?.cancel()
        val key = draftKey()
        draftSave =
            scope.launch {
                delay(DRAFT_SAVE_MS)
                cache.saveDraft(key, text)
            }
    }

    /**
     * ➤：那一句先进待发（编号 ＝ 投进队的 id，落库之后才交出去）；回执到之前不进消息流，在输入框上方那一排、可撤。
     * 没回执（断线 · 期限到了 · App 被杀）⇒ 留在待发，接上那台照同一个编号再交（[resend]）。
     */
    fun send(text: String) {
        val (localId, ids) = attach.handOver(text, "local-${UUID.randomUUID()}") ?: return
        draftSave?.cancel()
        val o = Outgoing(localId, text, DeliveryState.SENDING, null, attachments = ids)
        outgoing += o
        publish()
        val key = draftKey()
        scope.launch {
            // 草稿变待发：删草稿与落待发同一个事务。
            box.keep(key, o, sid)
            deliver(o)
        }
    }

    /**
     * 编辑已发的那几句（[SaidEdits]：草稿 · 问选项 · 确认那一下；聊天屏直接经它）。那几句进待发（确认那一下 · 开屏读回的）同普通那一句：
     * 上屏、交出去；没回执 ⇒ 接上那台照同一个编号再交（[resend]）。
     */
    internal val edits =
        SaidEdits(link, machine, cache, scope, { sid }, { os ->
            box.adopt(os)
            publish()
            resend()
        }, ::note) { texts, held, unclear -> _state.value = _state.value.copy(editDrafts = texts, editHeld = held, editUnclear = unclear) }

    /**
     * 撤待发里一句（见 [ChatOutbox.withdraw]），等那台答了才定：撤成了 ⇒ 字回到输入框（那台拒了的那一句不问那台，当场回：改了再送）；
     * 没撤成 ⇒ 同回执到了，字不回框；那一问没答复 ⇒ 字不回框，框下写那一问回来的那一句。
     * 是编辑的那一句 ⇒ 撤成了 · 没答复时它的编辑草稿留着字、不再带待发编号，不回输入框；没撤成照回执到了删编辑草稿。
     * 撤成了、编辑草稿却已不在（回执先到、照它删了）⇒ 字回输入框，不丢。
     * 编辑的那一句去问那台撤的那一下在编辑草稿里记成撤着（它只落在那里；那一句已不在待发里 ⇒ 不问、不记）：撤着时关屏 ⇒ 下次开屏不重交、接着问；撤着时不能再确认一次。
     * 接着问的那一句没答复 ⇒ 仍撤着（编辑草稿照旧记着），下回接上再问。
     */
    fun withdraw(localId: String) {
        box.withdraw(localId, sid, { edits.withdrawing(localId) }) { w ->
            when (w) {
                is Withdrawn.Back -> {
                    edits.unsent(localId)
                    if (!keptInEdit(w.o.rewind?.to)) recall(w.o.text)
                    w.queue?.let(queue::got)
                }
                is Withdrawn.In -> {
                    edits.landed(w.o)
                    queue.got(w.queue)
                    note(w.said)
                }
                is Withdrawn.Lost -> {
                    if (w.o !in outgoing) edits.unsent(localId)
                    w.said?.let(::note)
                }
            }
        }
    }

    /**
     * 撤输入队名单里一条（哪一端投的都撤得了；照编号请会话那台撤，见 [ChatQueue.cancel]）：撤成了字回到输入框；编辑的那一句同上；
     * 没撤成 ⇒ 框下照撤回包里那台那一句说。
     */
    fun cancelQueued(id: String) {
        val uuid = outgoing.firstOrNull { it.localId == id }?.rewind?.to
        sid?.let { queue.cancel(id, it, kept = ::note) { text -> if (!keptInEdit(uuid)) recall(text) } }
        edits.unsent(id)
    }

    /** 撤成了的那一句的字此刻留在编辑草稿里（[uuid] 是它编辑的那一句；普通的一句 ⇒ `null`，不在）：在 ⇒ 不再回输入框。 */
    private fun keptInEdit(uuid: String?): Boolean = uuid != null && uuid in _state.value.editDrafts

    /** 框下那一句（那台 · 连接层写好的，照摆）。 */
    private fun note(said: String) {
        _state.value = _state.value.copy(note = said)
    }

    /** 撤回的那一句回输入框（输入框那一侧接在原字后面另起一行，见 `ChatInput.kt`）。 */
    private fun recall(text: String) {
        val n = (_state.value.recall?.n ?: 0L) + 1
        _state.value = _state.value.copy(recall = Recall(text, n))
    }

    /** 待发里该再交的那几句照同一个编号再交一遍；那台连着 ⇒ 撤着、此刻没在问的那几句照同一个编号接着请它撤（不重交）。 */
    private fun resend() {
        if (sid == null) return
        if (link.state.value is LinkLine.Up) box.unasked().forEach(::withdraw)
        box.due().forEach { o -> scope.launch { deliver(o) } }
    }

    /** 换模型（见 [ChatChips.switchModel]）。 */
    fun switchModel(
        pick: AgentPick,
        effort: String?,
    ) = chips.switchModel(pick, effort)

    fun switchPermission(pick: AgentPick) = chips.switchPermission(pick)

    fun loadPicks() = chips.loadPicks(sid?.let(link.table.value.live::get)?.agentKind)

    /** ［+］面板打开（见 [ChatChips.loadCommands]）。 */
    fun loadCommands() = chips.loadCommands()

    /** ［+］面板里的一次性动作（压缩上下文 · 清空会话 · Skill）：同 ➤ 那一句一样进待发、投进那条会话的输入队。 */
    fun say(text: String) {
        if (sid == null) return
        val o = Outgoing("local-${UUID.randomUUID()}", text, DeliveryState.SENDING, null)
        outgoing += o
        publish()
        scope.launch {
            box.keep(PANEL_KEY, o, sid)
            deliver(o)
        }
    }

    fun rename(title: String) = chips.rename(title)

    /** ■：中断那条会话这一轮（`session-interrupt`：不进队、不靠持有输入）；中断那一条看记录。成了 · 不知道成没成不说（看记录），被拒 ⇒ chip 上方那一行照那台那一句。 */
    fun stop() {
        val s = sid ?: return
        scope.launch {
            val r = link.call(SessionInterrupt.COMMAND, SessionInterrupt.args(s), INPUT_MS)
            val said =
                if (r !is Reply.Ok) {
                    r.problem(machine, SessionInterrupt.COMMAND, link.offline.value)?.text
                } else {
                    (TerminalInput.of(r.data) as? TerminalInput.Result.Refused)?.said
                }
            if (said != null) _state.value = _state.value.copy(note = said)
        }
    }

    /**
     * 视口贴着底（屏上报，见 `ChatTranscript`）：贴着 ⇒ 手上只留最后 [KEEP_PAGES] 页，更早的按页丢（[ChatRecord.trimLocked]）；
     * 人往上翻着 · 从命中打开 · 跳到第一处失败 · 往上翻读回 ⇒ 不贴底、一页不丢，人滚回底才又丢。
     */
    fun follow(on: Boolean) = underLock { following = on }

    /** 往上翻（见 [ChatRecord.loadOlder]）：读回来的那一页人正要看，先不丢（屏上滚回底才又报贴着）。 */
    fun loadOlder() {
        following = false
        record.loadOlder()
    }

    /** 人说的那一句里的一张图：画到它那一格时按引用问那台要字节（`history-image`）；记录还没认出 · 问不到 · 解不开 ⇒ `null`（那一格留占位）。 */
    suspend fun image(img: SaidImage): ByteArray? {
        val p = record.path ?: return null
        val r = link.call(HistoryImage.COMMAND, HistoryImage.args(p, img.at, img.n, img.record), ChatReads.READ_MS)
        val data = (r as? Reply.Ok)?.let { HistoryImage.of(it.data) } ?: return null
        return runCatching { Base64.decode(data, Base64.DEFAULT) }.getOrNull()
    }

    /** 助手正文的一段建好了：问那台要这一段代码的高亮（`prose-hl`）；问不到 · 解不开 ⇒ `null`（照纯字）。 */
    suspend fun segHl(codes: List<HlCode>): SegHl? {
        val r = link.call(ProseHl.COMMAND, ProseHl.args(codes), ChatReads.READ_MS)
        return (r as? Reply.Ok)?.let { ProseHl.of(it.data) }
    }

    /** 思考展开那一刻：原文交那台解析成块树（`md-doc {as: prose}`）；问不到 · 解不开 ⇒ `null`（照原文的字）。 */
    suspend fun mdDoc(text: String): Doc? {
        val r = link.call(Commands.MdDoc.NAME, Commands.MdDoc.args(MdDocReq(text = text, `as` = MdAs.PROSE, refs = emptyList())), ChatReads.READ_MS)
        return (r as? Reply.Ok)?.let { Commands.MdDoc.reply(it.data) }
    }

    /**
     * 输入框的字或光标变了：问那台 `compose-hint`（见 [ComposeHints]）。问不成 ⇒ 那台那一句（[HintGot.Failed]）；新建会话还没 sid ⇒ 收起。
     */
    suspend fun hint(
        text: String,
        cursor: Int,
        fresh: Boolean,
    ): HintGot {
        val s = sid ?: return HintGot.Ok(ComposeHint(open = false, rows = emptyList(), said = null))
        val r = link.call(ComposeHintAsk.COMMAND, ComposeHintAsk.args(s, text, cursor, fresh), ChatReads.READ_MS)
        return when (r) {
            is Reply.Ok -> ComposeHintAsk.of(r.data)?.let { HintGot.Ok(it) } ?: HintGot.Failed(unreadableReply(machine, ComposeHintAsk.COMMAND, r.data.toString()).text)
            else -> HintGot.Failed(r.problem(machine, ComposeHintAsk.COMMAND, link.offline.value)?.text.orEmpty())
        }
    }

    /** ↑ 翻自己发过的：这条会话那几轮（那台 `history-turns` 手上那份，同电脑端；见 [SaidFlip]）。 */
    fun saidTurns(): List<TurnRow> = folds.rows()

    /** 那一轮开头那一句的原文：按行号取那一行记录（同编辑已发那一句的那份成品），是人说的才算；取不回 · 不是人说的 ⇒ `null`（翻的那一下跳过它）。 */
    suspend fun saidText(turn: TurnRow): String? {
        val p = record.path ?: return null
        val r = link.call(HistoryLines.COMMAND, HistoryLines.args(p, turn.line, turn.line + 1), ChatReads.READ_MS)
        val page = (r as? Reply.Ok)?.let { HistoryLines.of(it.data) } ?: return null
        return page.records
            .filterIsInstance<LineRecord.Said>()
            .firstOrNull { it.id == turn.uuid && it.human }
            ?.who
            ?.text
            ?.takeIf { it.isNotEmpty() }
    }

    /** 聊天屏进 / 出：进了名单这条会话的行才上流，退了就停（`stream-watch`）。 */
    fun visible(on: Boolean) {
        shown = on
        syncHold()
    }

    @Synchronized
    private fun syncHold() {
        val s = sid
        if (shown && s != null && attached) {
            if (holding == null) {
                holding = watch.hold(s)
                // 重新进名单：主线外清单照初次再读一遍（还没跟过的由跟读自己读）。
                branch.again()
            }
        } else {
            holding?.close()
            holding = null
        }
    }

    @Volatile private var attached = false

    fun close() {
        shown = false
        syncHold()
        scope.cancel()
    }

    /** 交那一句（见 [ChatOutbox.put]）；新建会话还没起好 ⇒ 先起（头一句随起交）。 */
    private suspend fun deliver(o: Outgoing) {
        // 正在交 · 两次再交排到了同一句、前一次已拿到回执 ⇒ 不再交。
        // 交之前已撤出待发（断着那一趟一起撤回输入框，见 [withdrawDown]）⇒ 不再起。
        if (o.inFlight || o.receipt || o !in outgoing) return
        // 起不来 ⇒ 那一句标未送达；已撤回输入框的（断着没起，见 [withdrawDown]）不再标。
        val s = sid ?: started(o)?.also { if (o.handed) return } ?: return if (o in outgoing) fail(o, permanent = false, text = null) else Unit
        // 起着的时候撤出了待发（字已回框）⇒ 起好也不交。
        if (o !in outgoing) return
        val receipt = box.put(o, s)
        edits.landed(o)
        // 这一问带回了回执 ⇒ 那一句此刻在哪照那台的名单（同桌面：回执那一下重问一次）；名单先说已送的不再重问。
        if (receipt) queue.read(s)
    }

    private fun mark(
        o: Outgoing,
        delivery: DeliveryState?,
        text: String?,
    ) = box.mark(o, delivery, text)

    private fun fail(
        o: Outgoing,
        permanent: Boolean,
        text: String?,
    ) = mark(o, if (permanent) DeliveryState.FAILED_PERMANENT else DeliveryState.FAILED, text ?: copyText("newSession.start.failed"))

    /** 新建会话起好、认出来了 ⇒ 它的 sid；起不来 ⇒ `null`（那一格已在 [ChatUiState.failure]）。几句同时等同一次起，头一句（[o]）随起交；
     * 那台说没交到（`prompt` 是 `refused`）⇒ 那句标未送达、能改的给［再发一次］（那时有 sid，投进输入队）：兜底，今天两家都作为启动参数交、起好就是交到了。
     * 头一句从定下随起交那一刻起撤不回（[Outgoing.opening]，不摆［撤回］）；定下之前已撤出待发 ⇒ 不起。 */
    private suspend fun started(o: Outgoing): String? {
        val d = draft ?: return null
        val job =
            lock.withLock {
                starting?.takeIf { it.isActive } ?: run {
                    if (o !in outgoing) return null
                    o.opening = true
                    publishLocked()
                    scope
                        .launch {
                            try {
                                start(d, o)
                            } finally {
                                o.opening = false
                                publish()
                            }
                        }.also { starting = it }
                }
            }
        job.join()
        return sid
    }

    private suspend fun start(
        d: ChatTarget.Draft,
        first: Outgoing,
    ) {
        _state.value = _state.value.copy(failure = null, drafting = false)
        // 选项打开时问过那台（起哪一家 · 默认号 · 最近的目录）；问不到 ⇒ 照存的那一家、从哪进来的目录交，认不出由那台那一句说。
        val p = picker?.takeIf { readyToStart(it) } ?: return
        val c = p.chosen()
        val args = SessionOpen.newIn(c.cwd, d.ticket, c.agent, first.text, c.account, c.noRotation, c.model, c.effort)
        val answer =
            when (val r = link.call(SessionOpen.COMMAND, args, NEW_MS)) {
                is Reply.Ok ->
                    SessionOpen.of(r.data)
                        ?: return failSession(unreadableReply(machine, SessionOpen.COMMAND, r.data.toString()).failure())
                else -> return failSession(r.problem(machine, SessionOpen.COMMAND, link.offline.value)?.failure())
            }
        val arrived =
            when (val a = arrivalOf(link, machine, answer, arrivalMs)) {
                is Arrival.Sid -> a.sid
                is Arrival.Missed -> return failSession(a.failed)
            }
        answer.prompt?.let { said ->
            first.handed = true
            val (delivery, text) = outcomeOf(said)
            // 随起交进去了（那台作为启动参数收下）⇒ 离开待发（说不准交没交到 ⇒ chip 上方那一行写那一句）；没交到 ⇒ 留在待发、能改的给［重试］（那时有 sid，走投进队）。
            if (delivery == DeliveryState.FAILED || delivery == DeliveryState.FAILED_PERMANENT) {
                mark(first, delivery, text)
            } else {
                box.received(first)
                text?.let { _state.value = _state.value.copy(note = it) }
            }
        }
        sid = arrived
        cache.bind(outgoing.map { it.localId }, arrived)
        _state.value = _state.value.copy(sid = arrived)
        syncHold()
        follow = scope.launch { attach(arrived, fresh = true) }
    }

    /**
     * 等选项问完（[NewSessionPicker.settled]）；那台断着 ⇒ 不起（不照默认选项起在家目录）：撤回输入框（[withdrawDown]）、回 false。
     * 接回之后再发照常起。
     */
    private suspend fun readyToStart(p: NewSessionPicker): Boolean {
        p.settled()
        if (link.state.value !is LinkLine.Down) return true
        withdrawDown()
        return false
    }

    /** 新建会话、那台断着：等着起的那几句撤出待发、字回到输入框（几句照先后另起一行接上），回到草稿、照核心那一句说。 */
    private fun withdrawDown() {
        val back = outgoing.toList().mapNotNull { box.drop(it.localId)?.text }
        if (back.isNotEmpty()) recall(back.joinToString("\n"))
        failSession(SessionFailure(null, link.offline.value))
    }

    /** 会话那一层没成：那一格上屏；新建会话还没起成 ⇒ 回到草稿（选项回来，改了再发）。 */
    private fun failSession(failed: SessionFailure?) {
        _state.value = _state.value.copy(failure = failed, drafting = draft != null && sid == null)
    }

    /** 先订上这条会话的 `line` 帧与 `from`（攒着），再读最后一屏；读完按行号接上攒着的，之后来一样接一样。[fresh]：刚起的那条（见 [freshPath]）。 */
    private suspend fun attach(
        s: String,
        fresh: Boolean = false,
    ) = coroutineScope {
        val events = Channel<Event>(Channel.UNLIMITED)
        val subscribed = CompletableDeferred<Unit>()
        val fromSubscribed = CompletableDeferred<Unit>()
        launch {
            link.lines.onSubscription { subscribed.complete(Unit) }.collect { if (it.sid == s) events.send(Event.Line(it)) }
        }
        launch {
            watch.from.onSubscription { fromSubscribed.complete(Unit) }.collect { if (it.sid == s) events.send(Event.From(it.seq)) }
        }
        subscribed.await()
        fromSubscribed.await()
        val at = jumpAt.also { jumpAt = null }
        // 先上缓存（离线也看得到上次那几条），再跟那台对齐；刚起的那条没有可上的。从一处命中打开 ⇒ 缓存里那一屏不上（只挂回待发）。
        if (!fresh) {
            lock.withLock {
                restorePendingLocked(s)
                record.restoreLocked(s, at)
            }
        }
        cache.viewed(s)
        launch { link.epoch.drop(1).collect { events.send(Event.Reconnected) } }
        launch {
            link.table
                .map { it.generation(s) }
                .distinctUntilChanged()
                .drop(1)
                .collect { events.send(Event.Reread) }
        }
        followLive(s)
        attached = true
        syncHold()
        watchRunning(s)
        with(chips) { watch(s) }
        // 找不到记录文件（那一句已上屏）⇒ 不退，等换了一条流 · 从头重读再找（[ChatRecord.awaitRecord]）。
        val (p, facts) = record.recordOf(s, fresh) ?: record.awaitRecord(s, fresh, events)
        record.path = p
        followTurns(s, p)
        followBranch(s, p)
        if (facts != null) chips.take(facts) else launch { chips.readFacts(p) }
        // 读没成（那一句已上屏）⇒ 照 [Aligning] 再读；成了之后断开再接上 ⇒ 从断处补。
        val align = Aligning(this, events).apply { done = lock.withLock { record.loadLocked(p, at) } }

        suspend fun take(e: Event) =
            lock.withLock {
                if (!align.done) {
                    align.take(e) { record.reloadLocked(p) }
                } else if (record.stepLocked(p, e) { folds.forget() }) {
                    publishLocked()
                    // 步骤那一态 · 状态一句跟着记录走：读进一批就再问一次会话事实（在路上就只记一次，回来再问）。
                    chips.refreshFacts(p)
                }
            }
        for (e in events) take(e)
    }

    /** 过程分段跟着记录问（见 [ChatTurns.follow]）：问之前取已拉到的最上面那一行，问到了在锁里接上、上屏。 */
    private fun CoroutineScope.followTurns(
        s: String,
        p: String,
    ) = folds.follow(this, p, link.table.map { it.live[s]?.face }, { record.head }) { block ->
        lock.withLock {
            if (record.path == p && block()) publishLocked()
        }
    }

    /** 主线外清单跟着这份记录读（见 [ChatBranch.follow]）：每一下在锁里改账、上屏；换了一份记录 ⇒ 不收。 */
    private fun CoroutineScope.followBranch(
        s: String,
        p: String,
    ) = branch.follow(this, s, p) { block ->
        lock.withLock {
            if (record.path == p) {
                block()
                publishLocked()
            }
        }
    }

    /** 待发里这条会话的那几句挂回来（见 [ChatOutbox.restore]）；那台此刻连着 ⇒ 当场照同一个编号再交 · 上次撤着的接着请那台撤（[resend]）。 */
    private suspend fun restorePendingLocked(s: String) {
        box.restore(s)
        if (link.state.value is LinkLine.Up) resend()
    }

    /**
     * 这条会话的活卡：只收它主运行那一处的整份（子运行的卡不进主线，同桌面主 tab）。换了一条流 ⇒ 核心交那一处空的，
     * 那台在新的那条上给名单里的会话补整卡。
     */
    private fun CoroutineScope.followLive(s: String) {
        launch {
            link.live.collect { c ->
                if (c.sid == s && c.run == null) _state.value = _state.value.copy(live = c.cards)
            }
        }
    }

    private fun CoroutineScope.watchRunning(s: String) {
        launch {
            link.table.collect { t ->
                // 只有那台判得出「在跑」才亮停止键；判不出（说不清 · 读记录中）不亮。
                val running = t.canStop(s)
                // 叫它什么 · 顶栏那一行照会话簿那几格（那台定的）；簿里没有 ⇒ 留着上一个。脸照簿里此刻那一张（走了的也在簿里）。
                val now = _state.value
                val seat = t.live[s]
                // 记录文件那一句照簿里那台写好的摆（簿里没说过 ⇒ 不画）。
                val next =
                    now.copy(
                        running = running,
                        label = seat?.label ?: now.label,
                        title = seat?.title ?: now.title,
                        face = t.face(s) ?: now.face,
                        fileNotice = t.fileNotice(s),
                    )
                if (next != now) _state.value = next
            }
        }
    }

    private fun readFailed(text: String?) {
        if (body.isEmpty()) failSession(text?.let { SessionFailure(null, it) }) else _state.value = _state.value.copy(historyError = text)
    }

    private fun publish() {
        scope.launch { lock.withLock { publishLocked() } }
    }

    /** 流只画记录；那台的名单在 [ChatUiState.queue]，还没回执的在 [ChatUiState.outbox]（输入框上方那一排）。 */
    private fun publishLocked() {
        val outbox = box.view()
        // 跟着尾巴：手上只留最后几页（单元表 · 流的长度都截在这里）。
        if (following) record.trimLocked()
        val units = body.units()
        // 落在一次工具调用的卡里：那张卡读到了 ⇒ 记成落点，之后不再每次找。
        landingTool?.let { t -> units.firstOrNull { it is RenderUnit.ToolCall && it.toolUseId == t }?.key }?.let {
            landingKey = it
            landingTool = null
        }
        val landing = landingKey
        _state.value = _state.value.copy(units = units, outbox = outbox, queue = queue.lines(), landing = landing, stream = branch.fold(folds.fold(units, landing)))
    }

    companion object {
        /** 打开一条先读最后这么多行；往上翻一次再多读这么多。 */
        const val PAGE_LINES = 60

        /** 跟着尾巴时手上留几页（[PAGE_LINES] 行一页；末页还没满的那一页另算）：手机视口的事，桌面不照它。 */
        const val KEEP_PAGES = 3

        /** 输入框停手这么久才存草稿。 */
        private const val DRAFT_SAVE_MS = 500L

        /** 愿意等新起的会话报到多久（`session-arrive` 的期限，那台照它减余量等）。 */
        const val ARRIVAL_MS = 45_000L

        /** 这边等起会话多久（`session-open` 是阻塞档：不交 `within_ms`、到点不撤单；第一句作为启动参数交，起好就回）。 */
        private const val NEW_MS = 45_000L

        /** ［+］面板动作进待发时交的那张「草稿」键（没有这张草稿：落待发不删任何一张）。 */
        private const val PANEL_KEY = "\u0000panel"
    }
}

/** 那台判的送没送到（`session-open` 回包里第一句的结局）⇒ 标与那一句（那台写好的整句，照摆）。能不能再发一次照那台给的下一步（[SentAct.RETRY]）。 */
private fun outcomeOf(res: TerminalInput.Result): Pair<DeliveryState?, String?> =
    when (res) {
        TerminalInput.Result.Delivered -> null to null
        is TerminalInput.Result.Unsure -> DeliveryState.UNSURE to res.note
        is TerminalInput.Result.Refused ->
            (if (SentAct.RETRY in res.acts) DeliveryState.FAILED else DeliveryState.FAILED_PERMANENT) to res.note
    }

/**
 * 会话那一层的失败（起不来 · 读不出记录 · 等不到报到），桌面那张卡同一份：[title] 标题（那台分了才有）· [said] 那一句，两样上屏；
 * [detail] 进［复制详情］（等不到报到 ⇒ 那个终端画面的末几行；没有 ⇒ 空）。字全是核心 / 那台写好的，手机不拆不拼。
 */
data class SessionFailure(
    val title: String?,
    val said: String,
    val detail: String = "",
)

/** 核心写好的一问一答失败 ⇒ 那一格（没有标题）。 */
internal fun Problem.failure(): SessionFailure = SessionFailure(null, text, detail)

/** 那台等不到报到时分好的三格 ⇒ 那一格：标题 · 那一句上屏，末几行进详情。 */
internal fun ArriveEnd.Missed.failure(): SessionFailure = SessionFailure(title, said, words.orEmpty())

/** 新起的那一条报到没有：报到了 ⇒ 它的 sid；没报到 ⇒ 上屏那一格。 */
private sealed interface Arrival {
    data class Sid(
        val sid: String,
    ) : Arrival

    data class Missed(
        val failed: SessionFailure?,
    ) : Arrival
}

/**
 * 报到没有由那台等、那台说（`session-arrive`，回包里那一问原样交回）；那台说不用等 ⇒ 照回包里的 sid。
 * [withinMs] 是愿意等多久（`session-arrive` 的期限，那台照它减余量等）。
 */
private suspend fun arrivalOf(
    link: CoreLink,
    machine: String,
    answer: SessionOpen.Answer,
    withinMs: Long,
): Arrival {
    val ask =
        answer.arrival
            ?: return answer.sid?.let { Arrival.Sid(it) } ?: Arrival.Missed(unreadableReply(machine, SessionOpen.COMMAND, answer.toString()).failure())
    val r = link.call(SessionArrive.COMMAND, SessionArrive.args(ask), withinMs)
    val end = (r as? Reply.Ok)?.let { SessionArrive.of(it.data) }
    return when {
        end is ArriveEnd.Arrived -> Arrival.Sid(end.sid)
        end is ArriveEnd.Missed -> Arrival.Missed(end.failure())
        r !is Reply.Ok -> Arrival.Missed(r.problem(machine, SessionArrive.COMMAND, link.offline.value)?.failure())
        else -> Arrival.Missed(unreadableReply(machine, SessionArrive.COMMAND, r.data.toString()).failure())
    }
}

/** 会话头的插件槽：插件经自己登记处那一行的 `host` 往这里接一颗（接在已有的后面）；顶栏照先后摆在「需手动」后、「终端」前。 */
@FeatureApi
val LocalHeadTools = staticCompositionLocalOf<List<@Composable (ChatHead) -> Unit>> { emptyList() }
