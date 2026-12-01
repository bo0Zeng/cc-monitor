package com.ccmonitor.mobile.ui.sessions

import android.os.ParcelFileDescriptor
import android.util.Log
import com.ccmonitor.mobile.cache.LocalCache
import com.ccmonitor.mobile.core.data.db.CommonGroupName
import com.ccmonitor.mobile.core.data.repo.HostRepository
import com.ccmonitor.mobile.link.CoreResident
import com.ccmonitor.mobile.link.HostBackends
import com.ccmonitor.mobile.link.PendingResend
import com.ccmonitor.mobile.link.hostOutbox
import com.ccmonitor.mobile.service.ChatsAlive
import com.ccmonitor.mobile.ssh.HostConnector
import com.ccmonitor.mobile.ssh.HostName
import com.ccmonitor.mobile.ssh.observeMachineNames
import com.ccmonitor.mobile.ui.sessions.asks.NeedsBoard
import com.ccmonitor.mobile.ui.sessions.asks.NeedsSource
import com.ccmonitor.mobile.ui.sessions.history.ChatsBoard
import com.ccmonitor.mobile.ui.sessions.history.RecentChats
import com.ccmonitor.mobile.ui.sessions.history.hostChats
import com.ccmonitor.mobile.ui.sessions.record.ChatController
import com.ccmonitor.mobile.ui.sessions.record.ChatOpen
import com.ccmonitor.mobile.ui.sessions.record.ChatViewModel
import com.ccmonitor.mobile.ui.sessions.record.ConnectionHolder
import com.ccmonitor.mobile.ui.sessions.record.attach.AttachStore
import com.ccmonitor.mobile.ui.sessions.record.editLanded
import com.ccmonitor.mobile.ui.sessions.record.editRefused
import com.ccmonitor.mobile.ui.sessions.record.editUnclear
import com.ccmonitor.mobile.ui.sessions.record.sentEdits
import com.ccmonitor.mobile.ui.sessions.record.sessionOf
import com.ccmonitor.mobile.ui.sessions.terminals.SessionTabManager
import com.ccmonitor.mobile.ui.sessions.terminals.SessionViewModel
import com.ccmonitor.mobile.ui.sessions.terminals.keys.KeysEditorViewModel
import com.ccmonitor.mobile.ui.sessions.terminals.keys.commonGroupName
import com.ccmonitor.mobile.ui.sessions.terminals.systemClipboard
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.map
import org.koin.android.ext.koin.androidContext
import org.koin.androidx.viewmodel.dsl.viewModel
import org.koin.dsl.bind
import org.koin.dsl.module
import java.io.File

/** sessions 的注入表：聊天 · 待发 · 需手动 · 会话屏 · 抽屉「最近」· 按键 · 终端 · 标签页。 */
internal val sessionsModule =
    module {
        // 新装种默认按键时「常用」那个组名照文案表（core-data 只收成品）。
        single { CommonGroupName(::commonGroupName) }
        // 聊天 VM 是薄壳，真身是 `ChatController`（single）持有的 `ChatSession`：下行不挂在 viewModelScope 上，
        // 离开聊天屏不会断。`key` 决定是哪个对话，同一对话在不同屏、不同 VM 实例之间必须给同一个 key。
        // 参数按类型取一件 `ChatOpen`，不按位置取几个裸串。
        viewModel {
            val open = it.get<ChatOpen>()
            val backends = get<HostBackends>()
            val cache = get<LocalCache>()
            // 草稿上的附件住应用私有目录（一台一格），被杀回来照样在。
            val attach = File(androidContext().filesDir, ATTACH_DIR)
            ChatViewModel(
                get<ChatController>().sessionOf(
                    open,
                    { h -> backends.of(h).also { f -> f.ensure() } },
                    backends::of,
                    cache::chat,
                    attachRoot = { h -> File(attach, h) },
                    fdOf = { f -> ParcelFileDescriptor.open(f, ParcelFileDescriptor.MODE_READ_ONLY).detachFd() },
                    changedOf = { h -> backends.of(h).changed },
                ),
            )
        }
        // 应用级的对话持有者，tail 活在这里，不活在屏幕里。逐出要记日志，否则「对话怎么没了」无从查起。
        single {
            // 持有和放手连接都经 HostConnector，DI 层不直接拿连接管理器。
            val connector = get<HostConnector>()
            ChatController(
                connections =
                    object : ConnectionHolder {
                        override fun retain(
                            hostId: String,
                            holder: String,
                        ) {
                            connector.retain(hostId, holder)
                        }

                        override fun release(
                            hostId: String,
                            holder: String,
                        ) {
                            connector.release(hostId, holder)
                        }
                    },
                onEvicted = { key, total ->
                    Log.w("ChatController", "对话数超过 ${ChatController.MAX_SESSIONS}，收掉最旧的一个（key=$key，累计 $total）")
                },
            )
        } bind ChatsAlive::class // 保活服务经这一口问（service 不认识 sessions）
        // 待发重交（进程级、开 app 就起）：那台一接上就把它名下各会话的待发照原编号重交，不等打开那条会话。
        single(createdAtStart = true) {
            val cache = get<LocalCache>()
            val attach = File(androidContext().filesDir, ATTACH_DIR)
            // 开着的那几条会话的待发归各自的会话交（同一个编号只一处交）。
            val chats = get<ChatController>()
            PendingResend(
                get<HostBackends>().feeds,
                { h ->
                    hostOutbox(
                        cache,
                        h,
                        AttachStore(File(attach, h))::sentOf,
                        { sentEdits(cache, h) },
                        { sid, id -> editLanded(cache.chat(h), sid, id) },
                        { sid, id, said -> editRefused(cache.chat(h), sid, id, said) },
                    ) { sid, id -> editUnclear(cache.chat(h), sid, id) }
                },
                CoroutineScope(SupervisorJob() + Dispatchers.Default),
            ) { chats.held }
        }
        // 跨会话的需手动板（进程级）：对起着的每条常驻流问一圈（逐台问 ＋ 合在核心），总览 · 聊天屏入口 · 聊天屏那一块都读它。
        single {
            NeedsBoard(
                get<HostBackends>().feeds.map { m -> m.mapValues { (_, f) -> NeedsSource(f, f.changed, f::handle) } },
                CoroutineScope(SupervisorJob() + Dispatchers.Default),
                CoreResident::needsAll,
            )
        }
        // 会话屏：参数 ＝ `parametersOf(当前那台)`；机器表照库里的先后。
        viewModel { params ->
            val make = hostChats(get(), get())
            ChatsBoard(
                params.get(0),
                get<HostRepository>().observeMachineNames(),
                make,
                CoreResident::searchAll,
                empty = get<HostBackends>().empty,
            )
        }
        // 抽屉「最近」：参数 ＝ `parametersOf(那台, 它的名字)`。
        viewModel { params ->
            val make = hostChats(get(), get())
            val host = HostName(params.get(0), params.get(1))
            RecentChats { scope -> make(host, scope) }
        }
        viewModel { KeysEditorViewModel(get(), get()) }
        // 终端连接编排 VM。位置参数与 `parametersOf(hostId, cd, tmuxSession, resume, run)`
        // 一一对应，空串是 null 的哨兵；按位取值是因为多参解构超过 detekt 上限。
        viewModel { params ->
            SessionViewModel(
                hostId = params.get(0),
                cdArg = params.get(1),
                tmuxArg = params.get(2),
                resumeArg = params.get(3),
                runArg = params.get(4),
                manager = get(),
                hostRepo = get(),
                identityRepo = get(),
                hostConnector = get(),
                backends = get(), // 这台的常驻流：终端那几件问那台核心
                copyToClipboard = systemClipboard(androidContext()),
            )
        }
        single { SessionTabManager() } // 多 tab 的应用级状态：打开的会话和按 key 保活的 ViewModelStore
    }

/** 草稿上的附件在应用私有目录里住哪一格（一台一个子目录）。 */
private const val ATTACH_DIR = "attach"
