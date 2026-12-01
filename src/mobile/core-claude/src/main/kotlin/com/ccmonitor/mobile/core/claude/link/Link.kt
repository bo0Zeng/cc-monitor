package com.ccmonitor.mobile.core.claude.link

import com.ccmonitor.mobile.core.wire.gen.AttachDo
import com.ccmonitor.mobile.core.wire.gen.AttachDone
import com.ccmonitor.mobile.core.wire.gen.AttachShown
import com.ccmonitor.mobile.core.wire.gen.BatchAnswer
import com.ccmonitor.mobile.core.wire.gen.BatchLine
import com.ccmonitor.mobile.core.wire.gen.Changed
import com.ccmonitor.mobile.core.wire.gen.LinkLine
import com.ccmonitor.mobile.core.wire.gen.LiveCards
import com.ccmonitor.mobile.core.wire.gen.MachineFix
import com.ccmonitor.mobile.core.wire.gen.MachineFixButton
import com.ccmonitor.mobile.core.wire.gen.MachineState
import com.ccmonitor.mobile.core.wire.gen.PhoneMenu
import com.ccmonitor.mobile.core.wire.gen.SessionBook
import com.ccmonitor.mobile.core.wire.gen.SessionBranch
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.emptyFlow

/** 正在装 / 更新那一句（成品写好的）；[bar] ⇒ 放字节那一段（屏上走一条进度条）。 */
data class Busy(
    val text: String,
    val bar: Boolean,
)

/*
 * 一台此刻怎样就是核心交的那一行（契约里的 [LinkLine]：通没通 ＋ 那台的状态成品 [MachineState]，后端 `deploy::machine` 定）；
 * 手机不另抄一份，下面几样只从成品里挑格。`null` ＝ 核心还没交过那一行（当正在连）。流自己在接（[LinkLine.Connecting]）时不另说。
 */

/** 装一次会好的那一颗（［安装］/［更新］：手机这一侧做得了的只有这两种）；成品没给 ⇒ `null`。 */
fun LinkLine?.deployFix(): MachineFixButton? = machineSaying()?.fixes?.firstOrNull { it.fix == MachineFix.INSTALL || it.fix == MachineFix.UPDATE }

/** 流通着或断着时那台的成品；正在连 · 还没交过 ⇒ `null`。 */
private fun LinkLine?.machineSaying(): MachineState? = if (this is LinkLine.Up || this is LinkLine.Down) machine else null

/**
 * 给一台装 / 更新后端这一趟做成了的那一句（话都是核心写好的）。走到哪一步 · 没做成为什么都在成品里（成品条那一格 `strip` · 问题行那一句）。
 */
sealed interface Deploying {
    /** 做完了：那一句（装上了 · 已是这一版 · 那台不比这一版旧）。 */
    data class Done(
        val text: String,
    ) : Deploying
}

/** 一台的常驻流对外的那几样：会话簿 · 记录行 · 一问一答 · 接上第几回。聊天屏只经它（测试给假的）。 */
interface CoreLink {
    /** 核心交的那一行（通没通 ＋ 那台的状态成品）：断着 ⇒ 屏上那几颗要连着那台的按钮都灰；核心还没交过 ⇒ `null`。 */
    val state: StateFlow<LinkLine?>

    /** 那台离线那一句，恒有：那台状态成品里连接层写好的那一句；成品还没到 ⇒ 状态不明那一句（未知不当离线）。出口照摆，不另补。 */
    val offline: StateFlow<String>

    /** 这台的会话簿：核心折好的整份（`face_core::book`，桌面同一份折法）。 */
    val table: StateFlow<SessionBook>
    val lines: SharedFlow<RecordLine>

    /** 活卡：某会话某运行此刻整份的卡（核心折好，只有名单里的会话）。可丢：丢了一格，下一格就是那一处的整份。 */
    val live: SharedFlow<LiveCards>

    /** 流上的 `session_branch`：一个会话的主线外清单的一截（「前 `at` 条照旧，其后换成 `off`」，段照 `runs`），只有名单里要了清单的会话。 */
    val branches: SharedFlow<SessionBranch>

    /** 流上的 `changed` 帧（哪一样变了 · 哪一个）：出口照它重读那一份；登录抽屉照 `login` 那一样收自己那份作业的结局。 */
    val changed: SharedFlow<Changed>

    /**
     * 接上第几回（还没接上过 ⇒ 0）。值变了 ＝ 换了一条流：之前在路上的问答作废（核心交回过「不知道」那一形 [Reply.Unsure]），
     * 断着那一段的 `line` 帧没收到 ⇒ 读过的正文要从断处补读。
     */
    val epoch: StateFlow<Long>

    /**
     * 一问一答。流没通（在建 · 在重接 · SSH 还没通）⇒ 先等它接上（至多 [withinMs]，等的那一段也算在里面）再问；
     * 走不通、要人动手的那几种 ⇒ 当场 [Reply.LinkDown]。期限到了核心补发撤单（那条命令撤不动的，那台握手时说过，核心照它不补）。
     */
    suspend fun call(
        cmd: String,
        args: Map<String, Any?>? = null,
        withinMs: Long = DEFAULT_CALL_MS,
    ): Reply

    /**
     * 分块传（循环在核心里，桌面同一份）：每一块等至多 [withinMs]，走到哪经 [moved]（已过字节 · 总数，不知道 ⇒ `-1`）；结局同 [call]。
     * [Transfer.Pull]：读进内存（不碰本机文件；字节走核心那一条原样字节流，收完才交），成了 ⇒ `data` 是 [Transfer.Pull.Got]（[Transfer.Pull.of] 取）。
     */
    suspend fun transfer(
        how: Transfer,
        withinMs: Long,
        moved: (Long, Long) -> Unit,
    ): Reply

    /** 一组一条命令走到哪（全部编号的都在这一条流上；按 [BatchLine.id] 认自己那一组）。 */
    val batches: SharedFlow<BatchLine>

    /** 核心里此刻有活在走（一组 · 一趟分块传，核心交的 `busy`）：保活服务照它判，切到后台活不断。 */
    val working: StateFlow<Boolean>

    /**
     * 落过盘、这一趟开起来接回来的那几组（[BatchLine.kept]）各自最后那一格：屏后开也照画。
     * 收场的那一格只交一次（交过 · 收场时 [batches] 上有人在看 ⇒ 不再交）。
     */
    fun resumed(): List<BatchLine>

    /**
     * 起一组（全过程与字在核心里，桌面同一份）：[want] 是要做什么 —— `delete {root, items [{rel, name, dir}]}` ·
     * `chmod {root, items [{rel, name}], mode}` · `copy {from, names, to}` ·
     * `download {folder, items [{path, name}], here}`（下到本机 [folder] 那一棵：`folder` 原样一串，每项要本机那一份时经 [LocalSaves] 开）·
     * `upload {root, shown, items [{name, fd}]}`（本机那几份上传进 `root`：`fd` 是现开、交出的描述符，交了就归核心；`shown` ＝ 那个目录在屏上那一串）·
     * `retry id` · `undo id`，入参由核心拼。回编号；这台不在 ⇒ 0。
     */
    suspend fun batch(want: Map<String, Any?>): Long

    /** 同名那一问的答（`null` ＝ 取消）。 */
    fun batchAnswer(
        id: Long,
        answer: BatchAnswer?,
    )

    /** 撤那一组（「停」）。 */
    fun batchStop(id: Long)

    /**
     * 输入框上方那一排附件（问收不收 · 送块 · 提交 · 断了重排的那一圈在核心里，桌面同一份）：[op] 是要做的那一下，
     * 回核心的答（`open` ⇒ 那一排的号；`take` ⇒ 编号）；核心读不懂 ⇒ `null`。
     */
    fun attach(op: AttachDo): AttachDone? = null

    /** 核心交的那一排（每变一次一格；按 [AttachShown.tray] 认自己那一排）。 */
    val attaches: Flow<AttachShown> get() = emptyFlow()

    /** 文件页选中这几项（[FilesLs.Entry.row]，那台交来的原行）此刻能做什么（核心照此刻那一台判：断着 · 那台做不到的命令）；核心那一行认不出 ⇒ `null`。 */
    fun picks(rows: List<Any?>): PhoneMenu?

    /** 断开这一条（有的话）、马上整份重来：停在要人动手那一步的（没装 · 起不来）也重拨。 */
    fun reconnect()
}

/**
 * 一台的［重试］（会话列表问题条 · 文件页那一屏走这同一条）：流断着 ⇒ 整份重接（停在要人动手那一步的也重拨；
 * 接上了 [CoreLink.epoch] · [CoreLink.state] 跟着变，看着它的那一处重问）；通着 ⇒ [ask] 重问。
 */
fun CoreLink.retry(ask: () -> Unit) = if (state.value is LinkLine.Down) reconnect() else ask()

/** 分块传哪一半（[CoreLink.transfer]）。 */
sealed interface Transfer {
    /** 拉进内存那一半：那台的 [path] 逐块读回、过 [cap]（门给的上限）就停；不碰本机文件。 */
    data class Pull(
        val path: RemotePath,
        val cap: Long,
    ) : Transfer {
        /** 读回的那一份：原样字节 ＋ 本机解不开时屏上那一句（核心写的）。 */
        class Got(
            val bytes: ByteArray,
            val undecodable: String,
        )

        companion object {
            /** 成了的那一份（[CoreLink.transfer] 收完那条流、配上回包里那一句交的 [Got]）；别的 ⇒ `null`。 */
            fun of(data: Any?): Got? = data as? Got
        }
    }
}

/** 一问一答默认等多久。 */
const val DEFAULT_CALL_MS: Long = 15_000L

/**
 * 一条会话「此刻有人在看」：看着的那一处拿一个 [hold]，不看了关掉；刚进名单那一格的 `from` 经 [from] 来。
 * 冷读完一份主线外清单 ⇒ [branchRead] 交读到哪儿（核心报名单时交它，那台之后只发变的；没交过的会话那台不发它的清单）。
 */
interface SessionWatch {
    val from: SharedFlow<WatchFrom>

    fun hold(sid: String): AutoCloseable

    /** [sid] 那条会话记录 [path] 的主线外清单冷读完了：读到第 [at] 条，摘要 [sum] 是最后一页那一格。 */
    fun branchRead(
        sid: String,
        path: String,
        at: Long,
        sum: String,
    )
}

/**
 * 一条入方向命令的结局（核心交回来的那一行，`IPC-PROTOCOL.md` §4）。[unsure]：不知道成没成（期限到 · 撤了 · 写出去之后断了），
 * 手机判这一样只这一处；[LinkDown] 是没交出去。
 */
sealed interface Reply {
    /** 不知道那台做没做：写口不说「失败」、照那台重读。 */
    val unsure: Boolean
        get() = this is TimedOut || this is Cancelled || this is Unsure

    /** `ok: true`；`data` 是命令的返回值（无返回值 ⇒ `null`）。 */
    data class Ok(
        val data: Any?,
    ) : Reply

    /**
     * `ok: false`：核心写好的失败（线上那一形 [com.ccmonitor.mobile.core.wire.gen.Failed]）：`code` 给程序认，`said` 原样上屏，
     * `detail` 进复制详情（时刻 · 机器 · 命令 · 码 · 原话都在里面）。帧面 `reply` 与一次性 CLI 的 stderr 信封是同一份（`IPC-PROTOCOL.md` §4 · §8）。
     */
    data class Failed(
        val failure: com.ccmonitor.mobile.core.wire.gen.Failed,
    ) : Reply

    /** 到了期限（核心已补发撤单）：[said] 原样上屏、[detail] 进复制详情，都是核心照通道那一份写好的（桌面同一句）。 */
    data class TimedOut(
        val said: String,
        val detail: String,
    ) : Reply

    /** 撤了（后端回 `cancelled` · 这边不等了）：[said] · [detail] 同 [TimedOut]。 */
    data class Cancelled(
        val said: String,
        val detail: String,
    ) : Reply

    /** 流断了 · 没接上：这一问没交出去。 */
    data object LinkDown : Reply

    /** 写出去之后断了：不知道那台做没做。[said] · [detail] 是核心照通道那一份写好的（桌面同一句）。 */
    data class Unsure(
        val said: String,
        val detail: String,
    ) : Reply

    /** 回包缺必填格（两端契约对不上）：原样带回。 */
    data class Unreadable(
        val raw: String,
    ) : Reply
}
