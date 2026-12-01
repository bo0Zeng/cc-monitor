package com.ccmonitor.mobile.ui.sessions.record

import com.ccmonitor.mobile.core.claude.link.CoreLink
import com.ccmonitor.mobile.core.claude.link.HistoryBranch
import com.ccmonitor.mobile.core.claude.link.Reply
import com.ccmonitor.mobile.core.claude.link.SessionWatch
import com.ccmonitor.mobile.core.claude.model.BranchFolds
import com.ccmonitor.mobile.core.claude.model.BranchList
import com.ccmonitor.mobile.core.claude.model.StreamItem
import com.ccmonitor.mobile.core.wire.gen.SessionBranch
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.onSubscription
import kotlinx.coroutines.launch

/**
 * 一条会话的主线外清单（Esc 回退掉的那几条）与回退框的开合：清单 ＝ `history-branch` 一页页读完的那一份，之后流上这份记录的 `session_branch` 一帧换一截
 * （[BranchList.put]）；开合按段首条 id 记在内存。读写都在 [ChatSession] 的锁里（那几问在锁外）。分段 · 框头那一句都是那台给的。
 */
internal class ChatBranch(
    private val link: CoreLink,
    private val watch: SessionWatch,
) {
    private var list = BranchList.EMPTY
    private val opened = HashSet<String>()

    /** 跟着的那一份（[follow] 交的）与那一趟：[again] 照它重来。 */
    private var following: Follow? = null
    private var job: Job? = null

    private class Follow(
        val scope: CoroutineScope,
        val sid: String,
        val path: String,
        val locked: suspend (() -> Unit) -> Unit,
    )

    /** 换了一条会话：清单与开合都清，不再跟。 */
    @Synchronized
    fun forget() {
        list = BranchList.EMPTY
        opened.clear()
        job?.cancel()
        job = null
        following = null
    }

    /**
     * 这一屏离开名单再拿回名单那一格：照初次再跟一遍（先订帧 · 冷读到头 · 交核心读到哪儿）—— 核心在离开名单那一下就丢了读到哪儿，
     * 那台在名单外不发它的帧，手上那份可能落下了。还没跟过 ⇒ 不读（[follow] 自己读）。
     */
    @Synchronized
    fun again() {
        val f = following ?: return
        job?.cancel()
        job = start(f)
    }

    fun toggle(run: String) {
        if (!opened.remove(run)) opened += run
    }

    /** 流（过程分段折好的那一份）照清单收框。 */
    fun fold(stream: List<StreamItem>): List<StreamItem> = BranchFolds.fold(stream, list, opened)

    /**
     * 跟着 [sid] 那份记录 [path]：先订流上的帧（攒着），再冷读到头，读完照到达先后接上攒着的，之后来一帧接一帧。
     * 每一下在 [locked] 里改账、上屏。冷读没成 ⇒ 不画框（流上的帧照接）。
     */
    @Synchronized
    fun follow(
        scope: CoroutineScope,
        sid: String,
        path: String,
        locked: suspend (() -> Unit) -> Unit,
    ) {
        val f = Follow(scope, sid, path, locked)
        following = f
        job?.cancel()
        job = start(f)
    }

    private fun start(go: Follow): Job {
        val (sid, path, locked) = Triple(go.sid, go.path, go.locked)
        return go.scope.launch {
            val frames = Channel<SessionBranch>(Channel.UNLIMITED)
            val subscribed = CompletableDeferred<Unit>()
            launch { link.branches.onSubscription { subscribed.complete(Unit) }.collect { if (it.sid == sid && it.path == path) frames.send(it) } }
            subscribed.await()
            // 几页不是同一份 ⇒ 条数交 0（那台整份发）。
            read(path)?.let { (cold, sum) ->
                locked { list = cold }
                watch.branchRead(sid, path, if (sum == null) 0L else cold.off.size.toLong(), sum.orEmpty())
            }
            for (f in frames) locked { list = list.put(f.at, f.off, f.runs) }
        }
    }

    /**
     * 冷读：照 `next` 一页页问到头 ⇒ 那一份 ＋ 交回核心报名单用的摘要：各页 `end` 一样（读的是同一份）⇒ 最后一页的 `sum`（清单前那几条的摘要）；
     * 不一样（两页之间记录变了，前几页可能是旧的，最后一页的 `sum` 作不了整份的保）⇒ `null`。有一页没问成 ⇒ `null`（整个）。
     */
    private suspend fun read(path: String): Pair<BranchList, String?>? {
        var got = BranchList.EMPTY
        var from = 0L
        var end: Long? = null
        var same = true
        while (true) {
            val page = (link.call(HistoryBranch.COMMAND, HistoryBranch.args(path, from), ChatReads.READ_MS) as? Reply.Ok)?.let { HistoryBranch.of(it.data) } ?: return null
            got = got.put(from, page.off, page.runs)
            same = same && (end == null || end == page.end)
            end = page.end
            from = page.next ?: return got to page.sum.takeIf { same }
        }
    }
}
