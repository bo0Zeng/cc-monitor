package com.ccmonitor.mobile.core.ssh

// 没有 DISCONNECTED：断开就是把会话条目整个移除，连接存活另由 isConnected 与流 EOF 反映。
enum class SessionStatus { CONNECTING, CONNECTED, RECONNECTING, ERROR }

/** 一个 SSH 会话的名义状态。 */
data class SessionState(
    val id: String,
    val hostId: String,
    val label: String,
    val status: SessionStatus,
    val error: String? = null,
)

/**
 * 名义状态算不算活跃：在连 · 连着 · 断了在重连都算（这一层还在等这台回来），ERROR 不算。
 * 还在等它回来的台数（`SshConnectionManager.activeCount`，保活服务照它判有没有活）先看它，ERROR 那几台再看拨号请求还交没交着。
 * 注意：这是会话的名义状态，不是底层连接的存活判据；底层断连由 exec 抛 `ConnectionDeadException` 等反应式入口反映。
 */
fun SessionState.countsAsActive(): Boolean = status in ACTIVE

private val ACTIVE = setOf(SessionStatus.CONNECTING, SessionStatus.CONNECTED, SessionStatus.RECONNECTING)
