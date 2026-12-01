package com.ccmonitor.mobile.core.rs

import org.junit.Assert.assertEquals
import org.junit.Test

/**
 * 待发那几口从 Kotlin 调得通（载宿主编的 `mobcore`）：一行 JSON 进、一行 JSON 出，读不动 ⇒ 空串。
 * 怎么判由核心判据管（`face_core::outbox`），形状往返由 `mobcore::outbox` 的单测管；这里只钉 JNI 那一层接着。
 */
class OutboxCoreTest {
    private fun item(id: String) =
        """{"id":"$id","sid":"s1","text":"t","rewind":null,"bornMs":null,"refused":null,""" +
            """"withdrawing":false,"unclear":false,"handed":true,"opening":false,"flying":false,"asking":false}"""

    @Test
    fun `每一口调得通、回的是核心那一份`() {
        assertEquals("""{"kind":"receipt","said":"q"}""", Core.outboxPutTry("""{"kind":"receipt","said":"q"}"""))
        assertEquals(
            """{"kind":"land","said":"q"}""",
            Core.outboxSettle("""{"at":"here","tried":{"kind":"receipt","said":"q"},"read":null,"id":"a"}"""),
        )
        assertEquals("""{"due":["resend"]}""", Core.outboxDue("""{"items":[${item("a")}],"now":0}"""))
        assertEquals("""{"kind":"ask","resumed":false}""", Core.outboxWithdrawPlan(item("a")))
        assertEquals(
            """{"kind":"lost","said":"x","keep":false}""",
            Core.outboxWithdrawEnd("""{"resumed":false,"answer":null,"said":"x"}"""),
        )
        assertEquals(
            """{"rows":[{"id":"a","text":"t","said":"d","tone":"faint","withdrawable":true}]}""",
            Core.outboxRows("""{"items":[${item("a")}],"down":{"heldSaid":"d","withdrawHeld":"w"},"now":0}"""),
        )
        assertEquals("""{"held":[],"unclear":[]}""", Core.outboxEdits("""{"items":[${item("a")}],"to":["u"]}"""))
    }

    @Test
    fun `读不动的入参回空串`() {
        listOf(Core::outboxPutTry, Core::outboxSettle, Core::outboxDue, Core::outboxWithdrawPlan, Core::outboxWithdrawEnd, Core::outboxRows, Core::outboxEdits)
            .forEach { assertEquals("", it("{")) }
    }
}
