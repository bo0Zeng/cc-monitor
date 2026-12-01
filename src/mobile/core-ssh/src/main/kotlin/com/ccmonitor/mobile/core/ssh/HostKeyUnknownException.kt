package com.ccmonitor.mobile.core.ssh

/**
 * 首见：库里没记过这台（或链上一台跳板），出示的那一枚也没人确认过 ⇒ 拨号核心拒连、不记（ack 的 `hostKeyUnknown`）。
 * 带那一枚指纹，确认页给人核对；人确认后带它再拨一次（拨号请求的 `confirmedHostKey`），核心接下、鉴权过了记进库。
 */
class HostKeyUnknownException(
    /** 核心写好的那一句（出口照摆、不另取文）：点名首见的是目标还是路上哪一台跳板（[host] · [port] 只是这一趟拨的目标）。 */
    val said: String,
    val host: String,
    val port: Int,
    /** 这一次出示的那一枚（`SHA256:…`）；空串表示核心没握到那一步。 */
    val offeredFingerprint: String,
    cause: Throwable? = null,
) : Exception(said, cause)
