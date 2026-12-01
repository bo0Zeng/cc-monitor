package com.ccmonitor.mobile.link

import com.ccmonitor.mobile.core.claude.link.CoreLink
import com.ccmonitor.mobile.core.claude.link.KeyAdd

/**
 * 推公钥：经这台的常驻流 [feed] 问 `authorized-keys-add`，把一行 OpenSSH 公钥并进那台的 `authorized_keys`。
 * 终端屏［推公钥］与换成密钥都用它；按台只在 `HostBackends.keys` 造。[machine] 是这台在手机上的名字（走不通时那一句里用）。
 */
class KeyPush(
    private val feed: CoreLink,
    private val machine: suspend () -> String,
) {
    /** 推 [key]；回那台写好的那一句（成了 · 已在都是）。没成 ⇒ 失败（那一句）。 */
    suspend fun push(key: String): Result<String> = feed.ask(machine(), KeyAdd.COMMAND, KeyAdd.args(key), KeyAdd::of)
}
