package com.ccmonitor.mobile.ui.sessions.asks

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import com.ccmonitor.mobile.core.claude.link.ResidentFeed
import kotlinx.coroutines.flow.Flow
import org.koin.compose.koinInject

/** 聊天屏那一块需手动的持有者：跟着这一屏的导航项（转屏不丢选到一半的）。 */
class NeedsViewModel(
    feed: ResidentFeed,
    board: NeedsBoard,
    hostId: String,
    sid: Flow<String?>,
    machine: String,
) : ViewModel() {
    val desk = NeedsDesk(feed, board.state, hostId, board::reask, sid, machine, viewModelScope)
}

/** 聊天屏那一块需手动的持有者。[key] 同那条对话的 key（一条对话一份）。 */
@Composable
fun rememberChatNeeds(
    key: String,
    hostId: String,
    feed: ResidentFeed,
    sid: Flow<String?>,
    machine: String,
): NeedsViewModel {
    val board = koinInject<NeedsBoard>()
    return viewModel(key = "needs/$key") { NeedsViewModel(feed, board, hostId, sid, machine) }
}

/** 聊天屏的需手动：钉条（输入框上方）· 替人答过的那一行 ＋ 答题抽屉。 */
@Composable
fun ChatNeeds(vm: NeedsViewModel) {
    val ui by vm.desk.state.collectAsStateWithLifecycle()
    val d = vm.desk
    // 已等照板上那一项的起点（核心收下那一刻已换成本机的）按此刻（墙钟，同核心）填。
    ui.bar?.let { NeedsBarView(it, System::currentTimeMillis, onAnswer = d::open) }
    ui.answered?.let { NeedsAnsweredView(it) }
    ui.sheet?.let {
        AskSheetView(
            it,
            System::currentTimeMillis,
            AskActions(
                pick = d::pick,
                sendNote = d::sendNote,
                cancelNote = d::cancelNote,
                toggle = d::toggle,
                other = d::other,
                next = d::next,
                dismiss = d::dismiss,
            ),
        )
    }
}
