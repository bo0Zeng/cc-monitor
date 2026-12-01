package com.ccmonitor.mobile.link

import com.ccmonitor.mobile.core.claude.link.Reply
import com.ccmonitor.mobile.core.copy.copyText
import com.ccmonitor.mobile.core.wire.gen.Failed
import com.ccmonitor.mobile.ui.sessions.record.FakeCoreLink
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Test

/** 推公钥（`KeyPush`）：一问 `authorized-keys-add {key}`，结局照回包那一句；手机不拼一条 shell 命令。 */
class KeyPushTest {
    private fun link(reply: Reply) = FakeCoreLink().apply { answer = { cmd, _ -> if (cmd == "authorized-keys-add") reply else Reply.LinkDown } }

    @Test
    fun `推公钥一问 authorized-keys-add，结局照回包那一句，没有一次 exec`() =
        runTest {
            val l = link(Reply.Ok(mapOf("outcome" to "already", "said" to copyText("mobKeyPush.result.already"))))
            val said = KeyPush(l) { "box" }.push("ssh-ed25519 AAAA k").getOrThrow()
            assertEquals(copyText("mobKeyPush.result.already"), said)
            assertEquals(listOf("authorized-keys-add" to mapOf("key" to "ssh-ed25519 AAAA k")), l.calls)
        }

    @Test
    fun `那台拒了 ⇒ 失败，那一句是那台写好的`() =
        runTest {
            val l = link(Reply.Failed(Failed("refused", "s-refused", "")))
            assertEquals("s-refused", KeyPush(l) { "box" }.push("k").exceptionOrNull()?.message)
        }
}
