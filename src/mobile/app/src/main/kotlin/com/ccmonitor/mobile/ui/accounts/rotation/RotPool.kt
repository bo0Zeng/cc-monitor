package com.ccmonitor.mobile.ui.accounts.rotation

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.ccmonitor.mobile.core.copy.copyText
import com.ccmonitor.mobile.core.ui.button.SecondaryButton
import com.ccmonitor.mobile.core.wire.gen.RotJoin
import com.ccmonitor.mobile.core.wire.gen.RotJoinRow
import com.ccmonitor.mobile.core.wire.gen.RotationViewReply
import com.ccmonitor.mobile.ui.common.AccountBadge
import com.ccmonitor.mobile.ui.common.PickRow
import com.ccmonitor.mobile.ui.common.SheetHead

/*
 * 轮换屏里池子版的几件（桌面 `rot-session.ts` · `rot-pool.ts` 同一套）：会话那一块的「轮换」开关 · 分到的号 · 理由 · 同池；
 * 设置页的「本机用」。字（理由那一句 · 号名 · 会话标题）都是那台写好的，这里只摆。
 */

/**
 * 会话那一块：「轮换」一行（那一格三选一：不轮换 · 本机池 · 自己一份，点开抽屉选；轮换着 ⇒「分到」分到的号，不轮换 ⇒「只用」在用的号）·
 * 理由一行 · 同池一行；顺序折在「更多」里（默认折着）。选项与字都照那台回的 `join`。
 */
@Composable
internal fun SeatBlock(
    ui: RotationUi,
    view: RotationViewReply,
    board: RotationBoard,
    onGoSession: (String) -> Unit,
    order: @Composable () -> Unit,
) {
    val muted = MaterialTheme.colorScheme.onSurfaceVariant
    val seat = view.seat
    val on = seat != null
    val join = view.join
    var picking by rememberSaveable { mutableStateOf(false) }
    Row(Modifier.fillMaxWidth().testTag(RotTags.SEAT), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(copyText("machinePage.tab.rot"), style = MaterialTheme.typography.bodyLarge)
        join?.let { j ->
            val now = j.choices.firstOrNull { it.value == j.value }
            PickField(now?.shown.orEmpty(), Modifier.weight(1f).testTag(RotTags.JOIN)) { picking = true }
        }
        Row(horizontalArrangement = Arrangement.End, verticalAlignment = Alignment.CenterVertically) {
            // 停发 ⇒ 没分到号，开关旁写那台那一句「停到 14:05」。
            seat?.hold?.let { Text(it, color = muted, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag(RotTags.HOLD)) }
            val at = if (on) seat.account else view.current.ifEmpty { null }
            at?.let {
                Text(if (on) copyText("rot.seat.at") else copyText("rot.seat.only"), color = muted, style = MaterialTheme.typography.bodyMedium)
                Plate(ui, it)
            }
        }
    }
    if (picking && join != null) {
        JoinSheet(join, onPick = { v ->
            picking = false
            board.join(v)
        }, onDismiss = { picking = false })
    }
    seat?.why?.let { Text(it, color = muted, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag(RotTags.WHY)) }
    val mates = seat?.mates.orEmpty()
    if (mates.isNotEmpty()) {
        FlowRow(Modifier.fillMaxWidth().testTag(RotTags.MATES), horizontalArrangement = Arrangement.spacedBy(12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(copyText("rot.seat.mates"), color = muted, style = MaterialTheme.typography.bodySmall)
            mates.forEach { m ->
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                    SecondaryButton(onClick = { onGoSession(m.sid) }, modifier = Modifier.testTag("rot-mate-${m.sid}")) {
                        Text(m.title, style = MaterialTheme.typography.bodySmall)
                    }
                    m.account?.let { Plate(ui, it) }
                }
            }
        }
    }
    var more by rememberSaveable { mutableStateOf(false) }
    RotHeader(copyText("rot.seat.more"), trailing = {
        Text(if (more) FOLD_OPEN else FOLD_CLOSED, color = muted)
    }, modifier = Modifier.testTag(RotTags.SEAT_MORE), onClick = { more = !more })
    if (more) Column { order() }
}

/** 「轮换」那一格的抽屉：每一项照那台写的字（不轮换 · 本机池 · 「自己一份」组名底下每一份）；灰着的写为什么、点不了；选中的打勾。 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun JoinSheet(
    join: RotJoinRow,
    onPick: (RotJoin?) -> Unit,
    onDismiss: () -> Unit,
) {
    ModalBottomSheet(onDismissRequest = onDismiss) {
        SheetHead(copyText("machinePage.tab.rot"), null)
        join.choices.forEachIndexed { i, c ->
            c.head?.let { head ->
                Text(
                    head,
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(start = 20.dp, top = 8.dp),
                )
            }
            PickRow(
                c.label,
                "rot-join-$i",
                second = c.why,
                selected = c.value == join.value,
                enabled = c.enabled,
                onClick = { if (c.enabled) onPick(c.value) },
            )
        }
        SheetEnd()
    }
}

/** 设置页最上面「本机用」一行：这台跑哪份（「不轮换」＋ 目录里每一份；当前 ＝ 目录的 `plan`）；选了交 `rotation-plan`。 */
@Composable
internal fun PlanRow(
    ui: RotationUi,
    board: RotationBoard,
) {
    val list = ui.list ?: return
    var picking by rememberSaveable { mutableStateOf(false) }
    Row(Modifier.fillMaxWidth().testTag(RotTags.PLAN), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(copyText("rot.plan.label"), color = MaterialTheme.colorScheme.onSurfaceVariant)
        PickField(list.plan.ifEmpty { copyText("rot.none.label") }, Modifier.weight(1f)) { picking = true }
    }
    if (picking) {
        PickSheet(list.strategies, list.plan, title = copyText("rot.plan.label"), none = true, settings = false, board = board, onPick = { id ->
            picking = false
            board.plan(id)
        }) { picking = false }
    }
}

@Composable
private fun Plate(
    ui: RotationUi,
    account: String,
) = AccountBadge(ui.plate(account)?.text, ui.plate(account)?.color, 16)

private const val FOLD_OPEN = "⌃"
private const val FOLD_CLOSED = "⌄"

/**
 * 设置页池子卡（`rotation-view {pool}` 的 `pool`）：卡头那一句（哪一家 · 几条会话）与此刻都是那台写好的；一号一张小卡 ——
 * 号牌 · 上面哪几条会话 · 照这样用到几点满 · 几点重置（两格的字也是那台写好的）。这台不轮换（没有行）⇒ 不画。
 */
@Composable
internal fun PoolCards(pool: RotationViewReply) {
    if (pool.pool.isNullOrEmpty()) return
    val muted = MaterialTheme.colorScheme.onSurfaceVariant
    Column(Modifier.fillMaxWidth().testTag(RotTags.POOL), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        RotHeader(copyText("rot.pool.title"), pool.title) { Text(pool.nowText, color = muted, style = MaterialTheme.typography.labelSmall) }
        pool.pool.orEmpty().forEach { r ->
            Column(Modifier.fillMaxWidth().testTag("rot-pool-${r.account}"), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    AccountBadge(r.plate.text, r.plate.color, 16)
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        r.sessions.forEach { Text(it.title, style = MaterialTheme.typography.bodyMedium) }
                    }
                }
                Row(Modifier.padding(start = 24.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    Text(r.fullAt, color = muted, style = MaterialTheme.typography.bodySmall)
                    Text(copyText("rot.pool.hReset"), color = muted, style = MaterialTheme.typography.bodySmall)
                    Text(r.resetsAt, color = muted, style = MaterialTheme.typography.bodySmall)
                }
            }
        }
    }
}
