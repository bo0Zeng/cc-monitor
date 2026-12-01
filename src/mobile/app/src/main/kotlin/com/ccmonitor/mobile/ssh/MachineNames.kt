package com.ccmonitor.mobile.ssh

import com.ccmonitor.mobile.core.data.db.Host
import com.ccmonitor.mobile.core.data.repo.HostRepository
import com.ccmonitor.mobile.core.rs.Core
import com.ccmonitor.mobile.core.wire.Wire
import com.ccmonitor.mobile.core.wire.gen.MachineRow
import com.ccmonitor.mobile.core.wire.gen.arr
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map

/** 每台的名字（拨号核心算的，同桌面那张表；跳板指的就是它），与 [hosts] 一一对应。要那份 .so；23→24 迁移经 AppModule 绑的 `MachineNamer` 拿它。 */
fun machineNames(hosts: List<Host>): List<String> =
    (Wire.read(arr(MachineRow.ADAPTER), Core.machines(hosts.machineTable())) ?: error("wire contract mismatch: machine rows"))
        .map { it.name }

/**
 * 照 [hosts] 那张表、按 id 取名字（[machineNames] 那一份，整张表只交核心算一次）；表里没有这一台（删了）⇒ 照 id。
 * 核心不在（缺那份 .so · 线上形状对不上）⇒ 照 [machineNames] 抛，不拿 label 顶：那时拨号同样拨不成。
 */
fun machineNameOf(hosts: List<Host>): (id: String) -> String {
    val names = hosts.map { it.id }.zip(machineNames(hosts)).toMap()
    return { id -> names[id] ?: id }
}

/** 表里 [id] 那一台的名字。 */
fun machineName(
    hosts: List<Host>,
    id: String,
): String = machineNameOf(hosts)(id)

/** 库里 [id] 那一台的名字。 */
suspend fun HostRepository.machineName(id: String): String = machineName(observeAll().first(), id)

/** 机器表里的一台：id ＋ 屏上的名字。 */
data class HostName(
    val id: String,
    val label: String,
)

/** 库里每台的 id 与名字（照库里的先后），跟着库变。 */
fun HostRepository.observeMachineNames(): Flow<List<HostName>> =
    observeAll().map { hs ->
        val name = machineNameOf(hs)
        hs.map { HostName(it.id, name(it.id)) }
    }
