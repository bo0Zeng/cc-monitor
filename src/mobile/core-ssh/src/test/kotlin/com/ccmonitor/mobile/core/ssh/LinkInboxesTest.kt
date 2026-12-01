package com.ccmonitor.mobile.core.ssh

import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * 链路编号 → 收件箱（[LinkInboxes]，不进 JNI）。核心给每条链路收尾时必交一次「没了」（`on_data(id, None)`），
 * 下行读者在 `Core.open` 回编号之前就起了：阶段行与「没了」都可能先于 Kotlin 认领到。
 */
class LinkInboxesTest {
    private fun bytes(s: String) = s.toByteArray()

    /** Kotlin 先关、核心随后补的下行与「没了」：不把那一格建回来，收尾后表里一格不剩（每关一条链路漏一个收件箱）。 */
    @Test
    fun whatTheCoreSendsAfterKotlinClosedDoesNotComeBack() {
        val boxes = LinkInboxes()
        boxes.claim(7)
        boxes.drop(7)
        boxes.data(7, bytes("late"))
        boxes.data(7, null)
        assertEquals("关了的链路又被建回来", 0, boxes.held)
    }

    /** 关了之后才到的下行不送达：认领过的那一格已经收尾。 */
    @Test
    fun lateBytesAfterCloseAreNotDelivered() =
        runTest {
            val boxes = LinkInboxes()
            val inbox = boxes.claim(7)
            boxes.drop(7)
            boxes.data(7, bytes("late"))
            assertTrue(inbox.receiveCatching().isClosed)
        }

    /** 核心先交「没了」、Kotlin 再关：关的那一下摘净。 */
    @Test
    fun aLinkTheCoreEndedFirstLeavesNothingOnceClosed() {
        val boxes = LinkInboxes()
        boxes.claim(3)
        boxes.data(3, null)
        boxes.drop(3)
        assertEquals(0, boxes.held)
    }

    /** `Core.open` 回编号之前就到的下行与「没了」：照先后交给随后认领的那一格。 */
    @Test
    fun whatArrivesBeforeTheHandleIsClaimedIsKeptInOrder() =
        runTest {
            val boxes = LinkInboxes()
            boxes.data(5, bytes("a"))
            boxes.data(5, bytes("b"))
            boxes.data(5, null)
            val inbox = boxes.claim(5)
            assertArrayEquals(bytes("a"), inbox.receiveCatching().getOrNull())
            assertArrayEquals(bytes("b"), inbox.receiveCatching().getOrNull())
            assertNull(inbox.receiveCatching().getOrNull())
            boxes.drop(5)
            assertEquals(0, boxes.held)
        }
}
