package com.ccmonitor.mobile.core.claude.link

import com.ccmonitor.mobile.core.claude.link.wire.RawPatch
import com.ccmonitor.mobile.core.claude.link.wire.rawPatch
import com.ccmonitor.mobile.core.wire.Wire
import com.ccmonitor.mobile.core.wire.gen.Allow
import com.ccmonitor.mobile.core.wire.gen.AnnotateReq
import com.ccmonitor.mobile.core.wire.gen.Annotated
import com.ccmonitor.mobile.core.wire.gen.AutoAnswer
import com.ccmonitor.mobile.core.wire.gen.Branch
import com.ccmonitor.mobile.core.wire.gen.BranchReq
import com.ccmonitor.mobile.core.wire.gen.Commands
import com.ccmonitor.mobile.core.wire.gen.GroupKind
import com.ccmonitor.mobile.core.wire.gen.GroupsHere
import com.ccmonitor.mobile.core.wire.gen.GroupsRead
import com.ccmonitor.mobile.core.wire.gen.HereGroup
import com.ccmonitor.mobile.core.wire.gen.HistoryGroup
import com.ccmonitor.mobile.core.wire.gen.HistoryHead
import com.ccmonitor.mobile.core.wire.gen.HistoryListReq
import com.ccmonitor.mobile.core.wire.gen.HistoryMachineRead
import com.ccmonitor.mobile.core.wire.gen.HistoryRow
import com.ccmonitor.mobile.core.wire.gen.HistorySort
import com.ccmonitor.mobile.core.wire.gen.LOCAL
import com.ccmonitor.mobile.core.wire.gen.Merged
import com.ccmonitor.mobile.core.wire.gen.NoArgs
import com.ccmonitor.mobile.core.wire.gen.Patch
import com.ccmonitor.mobile.core.wire.gen.SessionBook
import com.ccmonitor.mobile.core.wire.gen.SessionFace
import com.ccmonitor.mobile.core.wire.gen.SessionItem
import com.ccmonitor.mobile.core.wire.gen.SessionsBatchReq
import com.ccmonitor.mobile.core.wire.gen.Tone

/*
 * 核心成品的解码：只认格、不判、不写字。每一格的意思以命令参考（`src/shared/ccm/<功能>.md`）为准；
 * 形状对不上（缺必填格）⇒ `null`，由调用方报「两端契约对不上」，不补默认值。
 */

/** 一格写好的字 ＋ 它的语气。 */
data class Toned(
    val text: String,
    val tone: Tone?,
)

/** 一样此刻做不了 ⇒ 那台写好的那一句；做得了 ⇒ `null`。 */
fun Allow.blocked(): String? =
    when (this) {
        Allow.Yes -> null
        is Allow.No -> why
    }

/*
 * 会话簿（[SessionBook]）是嵌的 Rust 核心折好交来的整份（`face_core::book`，桌面壳同一份折法）：活着的（[SessionBook.live]）·
 * 走了的（[SessionBook.left]）· 顶替 · 重读几回 · 记录文件那一句 · 清单报完没有。这里只有几个读法，不折。
 */

/** 还没有一帧的那一本（连上之前 · 换了一条流）。 */
val EMPTY_BOOK: SessionBook = SessionBook(emptyMap(), emptyMap(), emptyMap(), emptyMap(), emptyMap(), emptyMap(), false)

/** 那一条此刻的整份脸：活的 ⇒ 最新状态那一张；走了的 ⇒ 去向那一张；簿里没有 ⇒ `null`。 */
fun SessionBook.face(sid: String): SessionFace? = live[sid]?.face ?: left[sid]?.face

/** 簿里每一条此刻的整份脸。 */
fun SessionBook.faces(): Map<String, SessionFace> = left.mapValues { it.value.face } + live.mapValues { it.value.face }

/** 那一条的记录被从头重读过几回（`session_file_reread`）：值变了 ⇒ 读过的那一代作废、整份重来。 */
fun SessionBook.generation(sid: String): Long = rereads[sid] ?: 0L

/** 那一条的记录文件最近怎么了，那台写好的那一句（`session_file_gone` · `session_file_reread`）；没说过 ⇒ `null`。出口照摆。 */
fun SessionBook.fileNotice(sid: String): String? = fileSaid[sid]

/** 那台说那一条此刻停得下（`face.can.stop`，一轮在跑时才是；聊天屏的停止键只认它）；不在 ⇒ 不算。 */
fun SessionBook.canStop(sid: String): Boolean = face(sid)?.can?.stop == Allow.Yes

/**
 * `history-list` 的一行与整份。手机只连一台、直接问那台的常驻：`origin` 交 [LOCAL]（那台眼里的这台）⇒
 * 那台自己的清单、并上那台的注解、筛、排（`history/history_list.rs` 头注；`origin` 必填，缺了那台答 `bad_args`）。
 * 回包是带键集合那一形（`SyncPatch`）：不带筛选那一问带着上次的记号问 ⇒ 没变 / 只给变了的那几行，照答换手上那一份在嵌的核心里
 * （`Core.listingKeep`，桌面同一份 `Hand::apply`），换好交回整份那一形；带筛选的不带记号、那台答整份。两样都交 [page]。
 */
object HistoryList {
    const val COMMAND: String = Commands.HistoryList.NAME

    /** 整份那一形（那台不带记号的回包 · 核心交回的手上那一份）⇒ 一份清单；不是整份 · 解不开 ⇒ `null`。 */
    fun of(data: Any?): HistoryListPage? = rawPatch(data)?.let(::page)

    /** 整份那一答 ⇒ 要画的清单：行照先后、每行与头交给同一个解码器；窗外还有 ⇒ [HistoryListPage.truncated]。不是整份 · 有一格解不开 ⇒ `null`。 */
    fun page(whole: RawPatch): HistoryListPage? {
        if (!whole.whole) return null
        val rows = whole.order.orEmpty().map { k -> whole.up[k]?.let { Wire.bind<HistoryRow>(it) } ?: return null }
        val info = whole.head?.let { Wire.bind<HistoryHead>(it.info) ?: return null }
        return HistoryListPage(rows, info?.groups.orEmpty(), info?.notice, (whole.head?.total ?: 0) > rows.size)
    }

    /** 入参：`origin` ＝ [LOCAL]；设了的筛选各带一格（与桌面历史同几个参数），没设的不带（那台照缺省）；带着上次的记号 [held] ⇒ 交回。 */
    fun args(
        ask: ListAsk,
        held: String? = null,
    ): Map<String, Any?> =
        Commands.HistoryList.args(
            HistoryListReq(
                origin = LOCAL,
                query = ask.query,
                sort = ask.sort?.wire,
                withinDays = ask.withinDays?.toLong(),
                hidden = ask.hidden.takeIf { it },
                held = held,
            ),
        )
}

/** 一台的清单：那一窗的行（照那台的先后）· 组 · 注解没并上那一句 · 窗外还有没有。 */
data class HistoryListPage(
    val rows: List<HistoryRow>,
    val groups: List<HistoryGroup>,
    val notice: String?,
    val truncated: Boolean,
)

/** 问 `history-list` 带的筛选：标题里的字 · 最近几天 · 排序 · 隐藏的也出。 */
data class ListAsk(
    val query: String? = null,
    val withinDays: Int? = null,
    val sort: ListSort? = null,
    val hidden: Boolean = false,
)

/** 筛选里那两样排序（界面的选项，各自的字由界面取）：上线交生成的 [HistorySort]。 */
enum class ListSort(
    val wire: HistorySort,
) {
    ACTIVITY(HistorySort.ACTIVITY),
    CREATED(HistorySort.CREATED),
}

/**
 * `history-branch`：一份记录的主线外清单（Esc 回退掉的那几条记录的 `id`）与后端分好的段，一页：清单里从第 [from] 条起的那几条。
 * 下一页从回包的 `next` 起；之后的由流上 `session_branch` 接着说（[CoreLink.branches]）。
 */
object HistoryBranch {
    const val COMMAND: String = Commands.HistoryBranch.NAME

    fun args(
        path: String,
        from: Long,
    ): Map<String, Any?> = Commands.HistoryBranch.args(BranchReq(path = path, from = from))

    fun of(data: Any?): Branch? = Commands.HistoryBranch.reply(data)
}

/**
 * `sessions-batch` 里进 · 出隐藏组那一样（与桌面历史 · 标签栏同一条命令）：手机直连那一台，那一项交 [LOCAL]（那台眼里的这台）。
 * 隐藏组取自核心合好的那一份里 `kind`=hidden 那一组（[groupOf]）；写哪一格 · 撤销交什么都由那台定：回包照生成的 `Commands.SessionsBatch.reply` 解，
 * 撤销那几问经 `Commands.SessionsBatch.args` 写成入参原样交回。
 */
object HiddenMove {
    const val COMMAND: String = Commands.SessionsBatch.NAME

    /** 合好的那一份里 `kind`=hidden 那一组的记录（进组那一问带它，那台对隐藏组只认 id）；没有那一组 ⇒ `null`。 */
    fun groupOf(read: GroupsRead): HereGroup? =
        read.groups.firstOrNull { it.kind == GroupKind.HIDDEN }?.let { HereGroup(it.id, it.name ?: it.title, it.made ?: 0L, it.named ?: 0L) }

    /** 进（[into]）· 出 [group] 那一组。 */
    fun args(
        sid: String,
        into: Boolean,
        group: HereGroup,
    ): Map<String, Any?> {
        // `op` 那一格生成的是 `Raw`（单元形与对象形并存的那一种枚举），照线上那一形写。
        val move =
            if (into) {
                mapOf("join" to HereGroup.ADAPTER.toJsonValue(group), "leave" to null)
            } else {
                mapOf("join" to null, "leave" to group.id)
            }
        return Commands.SessionsBatch.args(SessionsBatchReq(op = Json.raw(mapOf("move" to move)), items = listOf(SessionItem(LOCAL, sid))))
    }
}

/** `history-annotate`：改那台注解里的星标 · 标题 · 无人答时自动答（与桌面历史 · 标签栏同一条命令）。 */
object HistoryAnnotate {
    const val COMMAND: String = Commands.HistoryAnnotate.NAME

    /** 标星 / 取消标星。 */
    fun star(
        sid: String,
        on: Boolean,
    ): Map<String, Any?> = args(sid, Patch(starred = on))

    /** 改标题（去掉首尾空白）；留空 ⇒ 清掉、回到那台算的标题（`null` 在那台是「不改」，不交它）。 */
    fun rename(
        sid: String,
        title: String,
    ): Map<String, Any?> = args(sid, Patch(customTitle = title.trim()))

    /**
     * 「无人答时自动答」那一格：等 [min] 分钟没人答就替人答，`0` ＝ 关；替人答的那一句不动。
     * 改完那台推 `changed {needs}`，会话事实跟着重读（几档 · 此刻那一档照 `history-facts` 的 `autoAnswerChoices` · `autoAnswer`）。
     */
    fun autoAnswer(
        sid: String,
        min: Int,
    ): Map<String, Any?> = args(sid, Patch(autoAnswer = AutoAnswer(afterMin = min)))

    private fun args(
        sid: String,
        patch: Patch,
    ): Map<String, Any?> = Commands.HistoryAnnotate.args(AnnotateReq(sid = sid, patch = patch))

    /** 回包：改完的那一条 ＋ 改之前改过的名。 */
    fun of(data: Any?): Annotated? = Wire.bind<Annotated>(data)
}

/**
 * `groups-here`：手机直连一台、问它自己是主人的那一片（组的记录 · 带组或固定的会话，脸与标题是那台写好的）。
 * 几台那几片由核心合一次（[GroupsFace]，本机后端 `groups-read` 合各台那一份），不在这里合。
 */
object Groups {
    const val COMMAND: String = Commands.GroupsHere.NAME

    val ARGS: Map<String, Any?> = Commands.GroupsHere.args(NoArgs)

    /** 回包照 `cmd-wire` 那一形解得开 ⇒ 原样交回（交核心合的就是这一份）；缺必填格 ⇒ `null`。 */
    fun of(data: Any?): Any? = data.takeIf { Wire.bind<GroupsHere>(it) != null }

    /** 合好的那一份里没读全的那几句（读不到，照核心写的）。 */
    fun unread(r: GroupsRead): List<String> =
        r.machines.mapNotNull {
            when (val read = it.read) {
                is HistoryMachineRead.Stale -> read.why
                is HistoryMachineRead.Failed -> read.why
                is HistoryMachineRead.Ok, HistoryMachineRead.Unread -> null
            }
        }
}

/**
 * 几台搜内容问一圈、合成一份：逐台问 `history-search` 与合（`face_core::search::merge`，本机后端扇出完调的同一份）都在嵌的 Rust 核心（`search_all`），
 * 不交哪一台当信差。这里只交问哪几台（[NeedsFace.Host] 那一形）；答了没答上 · 没答上那一句 · 每行删除确认那一句都由核心照称呼写。
 */
object SearchMerge {
    /** [q] 搜的词（结果头那一句由核心写）；[hosts]：问哪几台，台序照给的 ⇒ 交核心的那一行。 */
    fun input(
        q: String,
        hosts: List<NeedsFace.Host>,
        withinMs: Long,
    ): String = Json.line(mapOf("q" to q, "hosts" to hosts.map(NeedsFace::host), "withinMs" to withinMs))

    /** 核心合好的那一行；读不动 ⇒ `null`。 */
    fun of(text: String): Merged? = Json.value(text)?.let { Wire.bind<Merged>(it) }
}
