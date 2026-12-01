package com.ccmonitor.mobile.cache

import com.ccmonitor.mobile.core.data.db.CacheDao
import com.ccmonitor.mobile.core.data.db.CachedSession
import com.ccmonitor.mobile.core.data.db.Draft
import com.ccmonitor.mobile.core.data.db.HandDao
import com.ccmonitor.mobile.core.data.db.PendingBatch
import com.ccmonitor.mobile.core.data.db.PendingSend
import com.ccmonitor.mobile.core.data.db.RecordPage
import com.ccmonitor.mobile.core.data.db.SyncAnchor
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Test

/**
 * 记录缓存每收一行不整份读库、开屏只上最后几页：DAO 换成内存替身，「读这一条全部页」那一口一调就报。
 * 夹具只造结构（页锚 · 空的 `rows[]`）。
 */
class LocalCacheTest {
    /** 记录页记在内存里；只认「末页」「最后几页」「写」，读全部页 ⇒ 报。 */
    private class Pages : CacheDao() {
        val rows = mutableListOf<RecordPage>()
        val asked = mutableListOf<String>()

        override suspend fun pages(
            hostId: String,
            sid: String,
        ): List<RecordPage> = error("读了这一条全部的页（只该读末页 · 最后几页）")

        override suspend fun lastPage(
            hostId: String,
            sid: String,
        ): RecordPage? {
            asked += "last"
            return rows.filter { it.sid == sid }.maxByOrNull { it.start }
        }

        override suspend fun lastPages(
            hostId: String,
            sid: String,
            n: Int,
        ): List<RecordPage> {
            asked += "last$n"
            return rows.filter { it.sid == sid }.sortedBy { it.start }.takeLast(n)
        }

        override suspend fun upsertPages(pages: List<RecordPage>) {
            rows.removeAll { r -> pages.any { it.sid == r.sid && it.start == r.start } }
            rows += pages
        }

        override suspend fun trimPages(
            hostId: String,
            sid: String,
            keep: Int,
        ) = Unit

        override suspend fun dropPages(
            hostId: String,
            sid: String,
        ) {
            rows.removeAll { it.sid == sid }
        }

        override suspend fun anchor(
            hostId: String,
            scope: String,
        ): SyncAnchor? = null

        override suspend fun upsertAnchor(anchor: SyncAnchor) = Unit

        override suspend fun dropAnchor(
            hostId: String,
            scope: String,
        ) = Unit

        override suspend fun viewedSessions(hostId: String): List<CachedSession> = emptyList()

        override suspend fun putViewed(s: CachedSession) = Unit

        override suspend fun evictPages(keep: Int) = Unit

        override suspend fun evictAnchors(keep: Int) = Unit

        override suspend fun evictSessions(keep: Int) = Unit

        override suspend fun dropSessions(hostId: String) = Unit

        override suspend fun dropHostPages(hostId: String) = Unit

        override suspend fun dropHostAnchors(hostId: String) = Unit
    }

    /** 这几条测不碰待发 · 草稿：一调就报。 */
    private object NoHand : HandDao() {
        override suspend fun pending(
            hostId: String,
            sid: String,
        ): List<PendingSend> = error("unused")

        override suspend fun duePending(hostId: String): List<PendingSend> = error("unused")

        override suspend fun insertPending(p: PendingSend) = error("unused")

        override suspend fun settle(
            id: String,
            outcome: String,
            attempts: Int,
            refusedSaid: String?,
        ) = error("unused")

        override suspend fun bind(
            ids: List<String>,
            sid: String,
        ) = error("unused")

        override suspend fun forget(ids: List<String>) = error("unused")

        override suspend fun draft(
            hostId: String,
            sid: String,
        ): Draft? = error("unused")

        override suspend fun drafts(hostId: String): List<Draft> = error("unused")

        override suspend fun putDraft(d: Draft) = error("unused")

        override suspend fun dropDraft(
            hostId: String,
            sid: String,
        ) = error("unused")

        override suspend fun batches(hostId: String): List<PendingBatch> = error("unused")

        override suspend fun putBatch(b: PendingBatch) = error("unused")

        override suspend fun dropBatch(
            hostId: String,
            ticket: String,
        ) = error("unused")
    }

    private fun page(i: Int) = RecordPage("h", "s", i * 10L, i * 10L + 10, "[]")

    @Test
    fun `末尾来一行 ⇒ 只问末页，不整份读这一条的页`() =
        runTest {
            val dao = Pages().apply { rows += (0..5).map(::page) }
            LocalCache(dao, NoHand).chat("h").append("s", listOf(mapOf("end" to 61L, "record" to null)), null)
            assertEquals(listOf("last"), dao.asked)
            assertEquals("接在末页上（页锚不变、到 61 为止）", 50L to 61L, dao.rows.maxBy { it.end }.let { it.start to it.end })
        }

    @Test
    fun `开屏 ⇒ 只问最后几页、交回的就是那几页（照先后）`() =
        runTest {
            val dao = Pages().apply { rows += (0..5).map(::page) }
            val got = LocalCache(dao, NoHand).chat("h").load("s")!!
            assertEquals(listOf("last${CacheDao.RECORD_CACHE_PAGES}"), dao.asked)
            assertEquals((0..5).map { it * 10L }.takeLast(CacheDao.RECORD_CACHE_PAGES), got.pages.map { it.start })
        }
}
