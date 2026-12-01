package com.ccmonitor.mobile.core.ssh

import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotSame
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * **SSH 那层跟着共用那条重连循环走，自己不拨、不判死、不退避**（手机上只有一条重连循环：嵌的核心里的 `resident-client`）。
 *
 * - 握着的那条死了 ⇒ 名义状态「重连中」，等共用那条报「够着那一台了」（[SshConnectionManager.loopReached]）才换一条；
 *   换的那条是同一份拨号身份（[SshTransport.again]：池里有活的就复用，拨号请求一字不差 ⇒ 常驻流那边看不出换了、不被打断）。
 * - 共用那条没报够着 ⇒ 干等多久都不自己拨。
 */
@OptIn(ExperimentalCoroutinesApi::class)
class FollowSharedLoopTest {
    private val id = "h1"

    @Test
    fun aDroppedHoldWaitsForTheSharedLoopAndNeverRedialsOnItsOwn() =
        runTest {
            val made = mutableListOf<FakeTransport>()
            val m = testManager(made)
            m.connect(id, id, "box", testCfg("a"))
            made.single().simulateDrop()
            advanceTimeBy(TEN_MINUTES_MS)
            advanceUntilIdle()
            assertEquals("自己又拨了一条", 1, made.size)
            assertTrue("自己又握了一条", made.single().derived.isEmpty())
            assertEquals(SessionStatus.RECONNECTING, m.sessions.value[id]?.status)
        }

    @Test
    fun whenTheSharedLoopReachesTheHostTheSshLayerTakesOneOnTheSameIdentity() =
        runTest {
            val made = mutableListOf<FakeTransport>()
            val m = testManager(made)
            m.connect(id, id, "box", testCfg("a"))
            val first = made.single()
            val dial = m.dialOf(id).first()
            first.simulateDrop()
            m.loopReached(id, true)
            advanceUntilIdle()
            val now = m.connection(id)
            assertNotSame("没换一条", first, now)
            assertSame("换的不是同一份身份上的那一条", first.derived.single(), now)
            assertEquals("又造了一份新身份（常驻流会被打断）", 1, made.size)
            assertEquals("拨号请求变了（常驻流会被打断）", dial, m.dialOf(id).first())
            assertEquals(SessionStatus.CONNECTED, m.sessions.value[id]?.status)
        }

    @Test
    fun aHoldThatDiesWhileTheLoopIsUpIsReplacedAtOnce() =
        runTest {
            val made = mutableListOf<FakeTransport>()
            val m = testManager(made)
            m.connect(id, id, "box", testCfg("a"))
            m.loopReached(id, true)
            advanceUntilIdle()
            assertTrue("握着的那条还活着就不该换", made.single().derived.isEmpty())
            made.single().simulateDrop()
            advanceUntilIdle()
            assertEquals(1, made.single().derived.size)
            assertEquals(SessionStatus.CONNECTED, m.sessions.value[id]?.status)
        }

    /** 握着的那条死了 ⇒ 报给共用那条（[SshConnectionManager.holdLost]：宿主报事、它当场再拨一拨），停在要人动手那一步的循环也被叫起来。 */
    @Test
    fun aDroppedHoldIsReportedSoTheSharedLoopDialsAgain() =
        runTest {
            val made = mutableListOf<FakeTransport>()
            val m = testManager(made)
            val lost = mutableListOf<String>()
            backgroundScope.launch(UnconfinedTestDispatcher(testScheduler)) { m.holdLost.collect { lost += it } }
            m.connect(id, id, "box", testCfg("a"))
            made.single().simulateDrop()
            advanceUntilIdle()
            assertEquals(listOf(id), lost)
        }

    /**
     * 冷启动时网不通：头一次就没够着那台（[HostUnreachedException]）⇒ 拨号请求照样交给共用那条（它在核心里自己再拨），
     * 它报够着之后这一层在同一份身份上接上 —— 网回来自己接上，不靠谁再点一下。没够着之外的失败（认证 · 钥匙变了）不交。
     */
    @Test
    fun aFirstConnectThatNeverReachedTheHostStillHandsTheDialToTheSharedLoop() =
        runTest {
            val made = mutableListOf<FakeTransport>()
            var offline = true
            val m = testManager(made) { if (offline) throw HostUnreachedException("拨号超时") }
            assertTrue(runCatching { m.connect(id, id, "box", testCfg("a")) }.isFailure)
            assertEquals(SessionStatus.ERROR, m.sessions.value[id]?.status)
            assertEquals(made.single().dialRequest, m.dialOf(id).first())
            offline = false
            m.loopReached(id, true)
            advanceUntilIdle()
            assertEquals(SessionStatus.CONNECTED, m.sessions.value[id]?.status)
            assertSame(made.single().derived.single(), m.connection(id))
        }

    @Test
    fun aFirstConnectRefusedByTheHostIsNotHandedOn() =
        runTest {
            val m = testManager { throw java.io.IOException("认证没过") }
            assertTrue(runCatching { m.connect(id, id, "box", testCfg("a")) }.isFailure)
            assertNull(m.dialOf(id).first())
        }

    @Test
    fun aLoopThatHasNotReachedTheHostIsNotFollowed() =
        runTest {
            val made = mutableListOf<FakeTransport>()
            val m = testManager(made)
            m.connect(id, id, "box", testCfg("a"))
            m.loopReached(id, true)
            m.loopReached(id, false)
            made.single().simulateDrop()
            advanceUntilIdle()
            assertTrue(made.single().derived.isEmpty())
            assertEquals(SessionStatus.RECONNECTING, m.sessions.value[id]?.status)
        }

    /**
     * 关了自动重连的那台断了：没人会重连它 ⇒ 名义状态 ERROR、不算在等它回来（保活照它自停）；不报给共用那条（报了它当场再拨）、不跟。
     */
    @Test
    fun aHostWithAutoReconnectOffIsNotFollowedAndStopsCountingAsConnected() =
        runTest {
            val made = mutableListOf<FakeTransport>()
            val m = testManager(made)
            val lost = mutableListOf<String>()
            backgroundScope.launch(UnconfinedTestDispatcher(testScheduler)) { m.holdLost.collect { lost += it } }
            m.connect(id, id, "box", testCfgP("a", ReconnectPolicy(auto = false)))
            made.single().simulateDrop()
            m.loopReached(id, true)
            advanceUntilIdle()
            assertTrue(made.single().derived.isEmpty())
            assertEquals("断了还说连着", SessionStatus.ERROR, m.sessions.value[id]?.status)
            assertEquals("死连接还算活的", 0, m.activeCount())
            assertTrue("关了自动重连还叫共用那条去拨", lost.isEmpty())
        }

    /**
     * 还在等它回来的台数（`activeCount`，保活服务照它判有没有活）：断了在重连那一段照样算 —— 算成 0 的话一切网保活就自停、
     * 进程被冻，共用那条重连循环跟着不跑。只在断开（用户断 · 持有者放光）时归零。
     */
    @Test
    fun aHoldThatIsReconnectingStillCountsUntilDisconnected() =
        runTest {
            val made = mutableListOf<FakeTransport>()
            val m = testManager(made)
            m.connect(id, id, "box", testCfg("a"))
            made.single().simulateDrop()
            advanceUntilIdle()
            assertEquals(SessionStatus.RECONNECTING, m.sessions.value[id]?.status)
            assertEquals("重连那一段算成没活", 1, m.activeCount())
            m.disconnect(id)
            assertEquals(0, m.activeCount())
        }

    /**
     * 冷启动没够着那台：名义状态 ERROR，可拨号请求已交共用那条、它还在替这台拨 ⇒ 照样算在等它回来；
     * 名义状态变 ERROR 那一下读到的就已经算上（保活那一侧照 `sessions` 那一下读数，读到中间那一刻的 0 就自停了）。
     */
    @Test
    fun aFirstConnectThatNeverReachedTheHostCountsFromTheMomentItFails() =
        runTest {
            val m = testManager { throw HostUnreachedException("拨号超时") }
            val seen = mutableListOf<Int>()
            backgroundScope.launch(UnconfinedTestDispatcher(testScheduler)) {
                m.sessions.collect { s -> if (s[id]?.status == SessionStatus.ERROR) seen += m.activeCount() }
            }
            assertTrue(runCatching { m.connect(id, id, "box", testCfg("a")) }.isFailure)
            assertEquals("没够着的那台算成没活", 1, m.activeCount())
            assertEquals("名义状态变 ERROR 那一下读到 0", listOf(1), seen)
            m.disconnect(id)
            assertEquals(0, m.activeCount())
        }

    /**
     * 断了以后跟着换那一下被那台拒了（认证没过 · 钥匙变了）：拨号请求还在，可那台在等人动手、不是在等网回来 ⇒ 不算，
     * 不然保活一直开到用户断开。
     */
    @Test
    fun aReconnectRefusedByTheHostStopsCounting() =
        runTest {
            var refuse = false
            val m = testManager { if (refuse) throw java.io.IOException("认证没过") }
            m.connect(id, id, "box", testCfg("a"))
            m.loopReached(id, true)
            refuse = true
            m.connection(id)!!.let { (it as FakeTransport).simulateDrop() }
            advanceUntilIdle()
            assertEquals(SessionStatus.ERROR, m.sessions.value[id]?.status)
            assertEquals("被拒了还算在等", 0, m.activeCount())
        }

    /** 那台拒了的首连（认证没过 · 钥匙变了）：没交拨号请求、没人在替它拨 ⇒ 不算。 */
    @Test
    fun aFirstConnectRefusedByTheHostDoesNotCount() =
        runTest {
            val m = testManager { throw java.io.IOException("认证没过") }
            assertTrue(runCatching { m.connect(id, id, "box", testCfg("a")) }.isFailure)
            assertEquals(0, m.activeCount())
        }

    @Test
    fun connectingAgainOnADeadHoldKeepsTheIdentity() =
        runTest {
            val made = mutableListOf<FakeTransport>()
            val m = testManager(made)
            m.connect(id, id, "box", testCfg("a"))
            val dial = m.dialOf(id).first()
            made.single().simulateDrop()
            val got = m.connect(id, id, "box", testCfg("a"))
            assertSame(made.single().derived.single(), got)
            assertEquals(1, made.size)
            assertEquals(dial, m.dialOf(id).first())
        }

    @Test
    fun disconnectDropsTheDialRequestAndStopsFollowing() =
        runTest {
            val made = mutableListOf<FakeTransport>()
            val m = testManager(made)
            m.connect(id, id, "box", testCfg("a"))
            made.single().simulateDrop()
            m.disconnect(id)
            m.loopReached(id, true)
            advanceUntilIdle()
            assertNull(m.dialOf(id).first())
            assertTrue(made.single().derived.isEmpty())
            assertNull(m.sessions.value[id])
        }

    private companion object {
        const val TEN_MINUTES_MS = 600_000L
    }
}
