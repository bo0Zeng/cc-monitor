package com.ccmonitor.mobile.ssh

import com.ccmonitor.mobile.core.copy.copyText
import com.ccmonitor.mobile.core.data.db.Host
import com.ccmonitor.mobile.core.data.db.isKeystoreBacked
import com.ccmonitor.mobile.core.data.repo.HostRepository
import com.ccmonitor.mobile.core.data.repo.IdentityRepository
import com.ccmonitor.mobile.core.rs.Core
import com.ccmonitor.mobile.core.ssh.AuthMethod
import com.ccmonitor.mobile.core.ssh.ConnectionConfig
import com.ccmonitor.mobile.core.ssh.ReconnectPolicy
import com.ccmonitor.mobile.core.wire.Wire
import com.ccmonitor.mobile.core.wire.gen.DialPlan
import com.ccmonitor.mobile.core.wire.gen.MachineCheck
import com.ccmonitor.mobile.core.wire.gen.arr
import com.ccmonitor.mobile.link.Problem
import com.ccmonitor.mobile.core.wire.gen.Host as WireHost

/**
 * 交拨号核心的那一形（`ssh_dial::machine::Host`）：`keyPath` 写这一台的 id —— 核心组好的请求里每一跳带着它，认证照它解。
 * 没写端口 ⇒ 不带 `port` 那一键，照拨号核心的缺省。
 */
fun Host.wire(): WireHost =
    WireHost(
        label = label,
        host = host,
        port = port?.toLong(),
        user = username,
        keyPath = id,
        addresses = addresses,
        jump = jump,
        connect = true,
    )

/** 这一端的机器表交核心的那一份（JSON 数组，一台一个 [wire]）。 */
fun List<Host>.machineTable(): String = arr(WireHost.ADAPTER).toJson(map { it.wire() })

/** 表里第 [at] 台交核心判：毛病（判法 · 说法与桌面 `machines-try` 同一处）＋ 那一台展开的拨号地址。要那份 .so。 */
fun machineCheck(
    table: List<Host>,
    at: Int,
): MachineCheck = Wire.read<MachineCheck>(Core.machineCheck(table.machineTable(), at)) ?: error("wire contract mismatch: machine check")

/**
 * 跳板设置坏了（成环 · 跳板机不在了 · 跳板机无密钥或密码 · 那一台不成立），拒连。[fixHostId] 是改哪一台能修好：界面据它给［编辑］。
 */
class JumpBroken(
    message: String,
    val fixHostId: String,
    /** 复制详情（核心拒的那一份：下层原话在里面；没有 ⇒ 空）。 */
    val detail: String = "",
) : IllegalStateException(message)

/**
 * 拨号没成那一下交给各页的那一份（文件页 · 会话页 · 主机连接同一处）：那一句 ＋ 复制详情——核心拒的（[JumpBroken]）带着它写好的那一份，
 * 别的只有那一句（没有说法 ⇒ 异常的类名）。
 */
fun Throwable.dialProblem(): Problem = Problem(message?.takeIf { it.isNotBlank() } ?: javaClass.simpleName, (this as? JumpBroken)?.detail.orEmpty())

/** 照这一端的机器表组 [target] 那一台的拨号（组法在拨号核心：地址展开 · 多跳跳板 · 成环与找不到就拒）。 */
fun interface DialPlanner {
    fun plan(
        hosts: List<Host>,
        target: Host,
    ): DialPlan
}

/** 生产那一份：名字与组法都问手机嵌的核心（`Core.machines` · `Core.dialPlan`）。 */
val CoreDialPlanner =
    DialPlanner { hosts, target ->
        Wire.read<DialPlan>(Core.dialPlan(hosts.machineTable(), machineName(hosts, target.id))) ?: error("wire contract mismatch: dial plan")
    }

/**
 * [host] 那一台的连接配置：核心照机器表（[hosts]，库里那一份；[host] 替掉库里同 id 的那一行）组好的那一份请求 ＋ 路上每一台的认证
 * （请求里每一跳写着那台的 id，认证照它解）。核心拒了 ⇒ [JumpBroken]（改这一台）；路上的跳板机没身份也没密码 ⇒ [JumpBroken]（改那一台）——
 * 绝不静默直连：那会绕过跳板这道安全边界，还会把「跳板坏了」报成「目标断开」。
 */
suspend fun planDial(
    host: Host,
    hosts: List<Host>,
    pendingIdentityId: String?,
    identityRepo: IdentityRepository,
    hostRepo: HostRepository,
    planner: DialPlanner = CoreDialPlanner,
): ConnectionConfig {
    val table = hosts.map { if (it.id == host.id) host else it }.let { t -> if (t.any { it.id == host.id }) t else t + host }
    val request =
        when (val plan = planner.plan(table, host)) {
            is DialPlan.Ready -> plan.request
            is DialPlan.Refused -> throw JumpBroken(plan.said, host.id, plan.detail.orEmpty())
        }
    val byId = table.associateBy { it.id }
    val hops = listOf(request.keyPath) + generateSequence(request.jump) { it.jump }.map { it.keyPath }.toList()
    val auths =
        hops.filterNotNull().associateWith { id ->
            val h = hopHost(byId[id], host)
            resolveHostAuth(h, pendingIdentityId.takeIf { h.id == host.id }, identityRepo, hostRepo)
        }
    return ConnectionConfig(request, auths, ReconnectPolicy(auto = host.autoReconnect))
}

/** 请求里那一跳写的那一台：表里没有 ⇒ 拒（改 [target]）；是跳板却没身份也没密码 ⇒ 拒（改那一台）。 */
private fun hopHost(
    h: Host?,
    target: Host,
): Host {
    val hop = h ?: throw JumpBroken(copyText("mobConnect.jump.missing"), target.id)
    if (hop.id != target.id && hop.login() == null) {
        throw JumpBroken(copyText("mobConnect.jump.noAuth", "label" to hop.label), hop.id)
    }
    return hop
}

/**
 * 按身份类型解析认证方式。先判类型再决定解不解密：Keystore 硬件身份没有私钥字节，走 [AuthMethod.KeystoreSigner]；
 * 导入或软件生成的身份解密私钥走 [AuthMethod.PrivateKey]。
 */
suspend fun resolveAuthMethod(
    authRef: String,
    identityRepo: IdentityRepository,
): AuthMethod {
    val identity = identityRepo.get(authRef) ?: error(copyText("mobConnect.identity.missing", "id" to authRef))
    return if (identity.isKeystoreBacked()) {
        AuthMethod.KeystoreSigner(requireNotNull(identity.keystoreAlias))
    } else {
        AuthMethod.PrivateKey(identityRepo.privateKey(authRef) ?: error(copyText("mobConnect.identity.noKey")))
    }
}

/** 一台登哪一种（[login]）。 */
enum class HostLogin { Key, Password }

/**
 * 一台登哪一种只判这一处：记着钥匙（`authRef`）先用钥匙；没有才用存的密码（`passwordEnc`）；都没有 ⇒ `null`（连接时临时选）。
 * 编辑页存时两者互斥；只有机器条上［换成密钥］那一下两者并存（密码留着给撤销）。认证分派与编辑页起手都照它。
 */
fun Host.login(): HostLogin? =
    when {
        authRef != null -> HostLogin.Key
        passwordEnc != null -> HostLogin.Password
        else -> null
    }

/**
 * 主机认证分派的唯一来源，终端和文件屏都走它：照 [login]；说不出 ⇒ 本次连接临时选的 [pendingIdentityId]。
 */
suspend fun resolveHostAuth(
    host: Host,
    pendingIdentityId: String?,
    identityRepo: IdentityRepository,
    hostRepo: HostRepository,
): AuthMethod {
    when (host.login()) {
        HostLogin.Key -> return resolveAuthMethod(requireNotNull(host.authRef), identityRepo)
        HostLogin.Password -> hostRepo.password(host)?.let { return AuthMethod.Password(it) }
        null -> Unit
    }
    val ref = pendingIdentityId ?: error(copyText("mobConnect.host.noAuth"))
    return resolveAuthMethod(ref, identityRepo)
}
