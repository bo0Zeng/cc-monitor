package com.ccmonitor.mobile.ui.screens

import com.ccmonitor.mobile.core.claude.link.Reply
import com.ccmonitor.mobile.core.claude.link.ScreenTap
import com.ccmonitor.mobile.core.data.repo.HostRepository
import com.ccmonitor.mobile.core.wire.gen.Changed
import com.ccmonitor.mobile.core.wire.gen.Command
import com.ccmonitor.mobile.core.wire.gen.Commands
import com.ccmonitor.mobile.core.wire.gen.LOCAL
import com.ccmonitor.mobile.core.wire.gen.ScreenList
import com.ccmonitor.mobile.core.wire.gen.ScreenListReq
import com.ccmonitor.mobile.core.wire.gen.ScreenShotReq
import com.ccmonitor.mobile.link.HostBackends
import com.ccmonitor.mobile.link.Problem
import com.ccmonitor.mobile.link.problem
import com.ccmonitor.mobile.link.unreadableReply
import com.ccmonitor.mobile.ssh.HostName
import com.ccmonitor.mobile.ssh.machineName
import com.ccmonitor.mobile.ssh.observeMachineNames
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.filter
import kotlinx.coroutines.flow.map
import org.koin.androidx.viewmodel.dsl.viewModel
import org.koin.dsl.module

/** screens 的注入表：屏幕页的 VM，读写接各台的常驻流。 */
internal val screensModule =
    module {
        viewModel { ScreensViewModel(CoreScreensReads(get(), get())) }
    }

/** 名单 · 截图的期限；开流的期限（远端那一形要在池里那条连接上另开一条通道）。 */
private const val ASK_MS = 15_000L
private const val OPEN_MS = 20_000L

/** 生产那一份：每台问它的常驻流（[HostBackends]），机器表照库。 */
internal class CoreScreensReads(
    private val backends: HostBackends,
    private val hosts: HostRepository,
) : ScreensReads {
    override val machines: Flow<List<HostName>> = hosts.observeMachineNames()

    override suspend fun list(hostId: String): Ask<ScreenList> = ask(hostId, Commands.ScreenList, ScreenListReq(LOCAL)) { it }

    override suspend fun give(
        hostId: String,
        screen: String,
    ): Ask<Unit> = ask(hostId, Commands.ScreenShot, ScreenShotReq(machine = LOCAL, screen = screen, give = true)) { }

    override fun changed(hostId: String): Flow<Unit> =
        backends
            .of(hostId)
            .changed
            .filter { it is Changed.Screens }
            .map { }

    override suspend fun tap(
        hostId: String,
        screen: String,
        hold: Boolean,
        bytes: (ByteArray) -> Unit,
        credit: () -> Unit,
        end: (String?) -> Unit,
    ): Ask<ScreenTap> {
        val feed = backends.of(hostId)
        return feed.screen(screen, hold, OPEN_MS, bytes, credit, end)?.let { Ask.Got(it) }
            ?: Ask.Down(Problem(feed.offline.value, ""))
    }

    private suspend fun <Q, R, T> ask(
        hostId: String,
        command: Command<Q, R>,
        req: Q,
        read: (R) -> T,
    ): Ask<T> {
        val feed = backends.of(hostId)
        val r = feed.call(command.name, command.args(req), ASK_MS)
        val machine = hosts.machineName(hostId)
        r.problem(machine, command.name, feed.offline.value)?.let { return Ask.Down(it) }
        val data = (r as Reply.Ok).data
        return command.reply(data)?.let { Ask.Got(read(it)) } ?: Ask.Down(unreadableReply(machine, command.name, data.toString()))
    }
}
