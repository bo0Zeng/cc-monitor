package com.ccmonitor.mobile.link

import android.util.Log
import com.ccmonitor.mobile.core.claude.link.EmbeddedBuild
import com.ccmonitor.mobile.core.claude.link.KeptBatches
import com.ccmonitor.mobile.core.claude.link.LocalSaves
import com.ccmonitor.mobile.core.claude.link.ResidentCore
import com.ccmonitor.mobile.core.claude.link.ResidentFeed
import com.ccmonitor.mobile.core.copy.copyText
import com.ccmonitor.mobile.core.wire.gen.FleetLines
import com.ccmonitor.mobile.ssh.HostConnector
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.time.ZoneId
import java.util.concurrent.ConcurrentHashMap

/**
 * 每台一条常驻流（[ResidentFeed]），进程级（聊天 · 列表 · 用量共用同一条）。流本身在嵌的核心里，
 * **它就是手机上唯一那条重连循环**；SSH 那层（终端 · 文件）跟着它走。这里只接几根线：
 * - 这台的拨号请求（[HostConnector.dialOf]，SSH 那层连上过就一直在）⇒ 交核心；有拨号请求的每一台都起一条（[HostConnector.dialing]）。
 * - 它报的 SSH 够没够着（与流通不通分开：常驻后端起不来时也照样够着）⇒ 原样转给 SSH 那层（[HostConnector.loopReached]）；
 *   SSH 那层握着的那条死了 ⇒ 叫醒它（[HostConnector.holdLost]）。终端是逃生口，不跟着后端卡住。
 * - 这台叫什么。
 */
class HostBackends(
    private val connector: HostConnector,
    private val labelOf: suspend (hostId: String) -> String,
    /** 这台在做的几组落盘那一份（`LocalCache.batches`）。 */
    private val keptOf: (hostId: String) -> KeptBatches,
    /** 下到本机那一侧（核心要本机那一份时在这里开 · 删；`TreeFolder`）。 */
    val saves: LocalSaves,
    /** 包里那几格后端解到私有目录、交核心的那一段（装 / 更新后端用；解压在 IO 线程上）。 */
    private val backendSlots: () -> String = { "[]" },
    private val core: ResidentCore = CoreResident,
) {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val byHost = ConcurrentHashMap<String, ResidentFeed>()
    private val feedsFlow = MutableStateFlow<Map<String, ResidentFeed>>(emptyMap())

    /** 此刻起着的那几条（按台；跨会话的需手动板交核心对这几条问一圈，不为它另连）。 */
    val feeds: StateFlow<Map<String, ResidentFeed>> = feedsFlow.asStateFlow()

    private val fleetFlow = MutableStateFlow<FleetLines?>(null)

    /** 首屏那一句（核心照手上看着的每台合的，哪一条流交的都是整份；还没交 ⇒ `null`）：会话列表空着时照摆。 */
    val empty: StateFlow<FleetLines?> = fleetFlow.asStateFlow()

    init {
        scope.launch { connector.dialing.collect { ids -> ids.forEach { of(it).ensure() } } }
        // SSH 那层握着的那条死了 ⇒ 交给这台的常驻流当一件事（当场再拨；停在要人动手那一步的也叫起来）。
        scope.launch { connector.holdLost.collect { of(it).wake() } }
    }

    // computeIfAbsent：原子，一台只起一条（多起一条的那份也会往 SSH 那层报「没够着」）。
    fun of(hostId: String): ResidentFeed =
        byHost.computeIfAbsent(hostId) { feed(it) }.also { f -> if (feedsFlow.value[hostId] !== f) feedsFlow.update { it + (hostId to f) } }

    /** 要这台核心做的终端那几件（[TerminalOps]）：走这台的常驻流，走不通时那一句里用这台的名字。按台只在这里造。 */
    fun terminals(hostId: String): TerminalOps = TerminalOps(of(hostId)) { labelOf(hostId) }

    /** 往这台推公钥（[KeyPush]）：走这台的常驻流。按台只在这里造。 */
    fun keys(hostId: String): KeyPush = KeyPush(of(hostId)) { labelOf(hostId) }

    /** 给这台装 / 更新后端（判定与做法在核心；走到哪在那台的状态成品里，结局经 [ResidentFeed.deploying]）。 */
    fun deploy(hostId: String) = of(hostId).deploy { withContext(Dispatchers.IO) { backendSlots() } }

    /** App 回到前台 · 网络回来了 / 变了：每台交给核心（[ResidentFeed.wake]：连着的当场问活，断着的当场再接）。 */
    fun wake() = byHost.values.forEach(ResidentFeed::wake)

    private fun feed(hostId: String): ResidentFeed {
        val reported = ConcurrentHashMap.newKeySet<String>()

        // 两端契约对不上：一种报一次，进日志。
        fun onBreak(what: String) {
            if (reported.add(what.substringBefore('：'))) Log.w(TAG, "$hostId：$what")
        }
        return ResidentFeed(
            scope = scope,
            core = core,
            machine = { labelOf(hostId) },
            ssh = connector.dialOf(hostId),
            mine = EmbeddedBuild.ID,
            tz = ZoneId.systemDefault().id,
            unknown = copyText("runs.state.unknown"),
            kept = keptOf(hostId),
            saves = saves,
            onBreak = ::onBreak,
            onFleet = { fleetFlow.value = it },
        ).also { f -> scope.launch { f.sshReached.collect { connector.loopReached(hostId, it) } } }
    }

    private companion object {
        const val TAG = "HostBackend"
    }
}
