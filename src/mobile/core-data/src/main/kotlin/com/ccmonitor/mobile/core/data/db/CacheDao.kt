package com.ccmonitor.mobile.core.data.db

import androidx.room.Dao
import androidx.room.Query
import androidx.room.Transaction
import androidx.room.Upsert

/** 缓存库那三张表的存取（[CachedSession] · [RecordPage] · [SyncAnchor]）。只搬原样，不认 JSON 里的格。 */
@Dao
abstract class CacheDao {
    // ---- 看过哪几条 --------------------------------------------------------

    @Query("SELECT * FROM sessions WHERE hostId = :hostId")
    abstract suspend fun viewedSessions(hostId: String): List<CachedSession>

    @Upsert
    protected abstract suspend fun putViewed(s: CachedSession)

    /**
     * 不在最近看过的 [keep] 条里的会话，记录页与续点都删掉（淘汰不上屏：那一条下次点开从那台重读）。
     * 跨机器算：手机上一共留 [keep] 条。
     */
    @Query(
        "DELETE FROM record_pages WHERE NOT EXISTS (SELECT 1 FROM (SELECT hostId, sid FROM sessions " +
            "ORDER BY viewedAt DESC LIMIT :keep) k WHERE k.hostId = record_pages.hostId AND k.sid = record_pages.sid)",
    )
    protected abstract suspend fun evictPages(keep: Int)

    @Query(
        "DELETE FROM sync_anchors WHERE NOT EXISTS (SELECT 1 FROM (SELECT hostId, sid FROM sessions " +
            "ORDER BY viewedAt DESC LIMIT :keep) k WHERE k.hostId = sync_anchors.hostId AND k.sid = sync_anchors.scope)",
    )
    protected abstract suspend fun evictAnchors(keep: Int)

    @Query(
        "DELETE FROM sessions WHERE NOT EXISTS (SELECT 1 FROM (SELECT hostId, sid FROM sessions " +
            "ORDER BY viewedAt DESC LIMIT :keep) k WHERE k.hostId = sessions.hostId AND k.sid = sessions.sid)",
    )
    protected abstract suspend fun evictSessions(keep: Int)

    /** 点开了一条：记下时刻，顺手把超出最近 [keep] 条的那几条淘汰掉（记录页 · 续点 · 看过的那一行一起）。 */
    @Transaction
    open suspend fun viewed(
        hostId: String,
        sid: String,
        at: Long,
        keep: Int = RECORD_CACHE_SESSIONS,
    ) {
        putViewed(CachedSession(hostId, sid, at))
        evictPages(keep)
        evictAnchors(keep)
        evictSessions(keep)
    }

    // ---- 记录页 · 续点 -----------------------------------------------------

    @Query("SELECT * FROM record_pages WHERE hostId = :hostId AND sid = :sid ORDER BY start")
    abstract suspend fun pages(
        hostId: String,
        sid: String,
    ): List<RecordPage>

    /** 这一条的末页（末尾接行只要它）；没有 ⇒ `null`。 */
    @Query("SELECT * FROM record_pages WHERE hostId = :hostId AND sid = :sid ORDER BY start DESC LIMIT 1")
    abstract suspend fun lastPage(
        hostId: String,
        sid: String,
    ): RecordPage?

    /** 这一条最后 [n] 页，照先后（开屏只上这几页）。 */
    @Query(
        "SELECT * FROM (SELECT * FROM record_pages WHERE hostId = :hostId AND sid = :sid ORDER BY start DESC LIMIT :n) " +
            "ORDER BY start",
    )
    abstract suspend fun lastPages(
        hostId: String,
        sid: String,
        n: Int,
    ): List<RecordPage>

    @Upsert
    protected abstract suspend fun upsertPages(pages: List<RecordPage>)

    /** 这一条只留最后 [keep] 页，更早的删掉（往上翻那一段照那台重读）。 */
    @Query(
        "DELETE FROM record_pages WHERE hostId = :hostId AND sid = :sid AND start < (SELECT MIN(start) FROM " +
            "(SELECT start FROM record_pages WHERE hostId = :hostId AND sid = :sid ORDER BY start DESC LIMIT :keep))",
    )
    protected abstract suspend fun trimPages(
        hostId: String,
        sid: String,
        keep: Int,
    )

    @Query("DELETE FROM record_pages WHERE hostId = :hostId AND sid = :sid")
    protected abstract suspend fun dropPages(
        hostId: String,
        sid: String,
    )

    @Query("SELECT * FROM sync_anchors WHERE hostId = :hostId AND scope = :scope")
    abstract suspend fun anchor(
        hostId: String,
        scope: String,
    ): SyncAnchor?

    @Upsert
    abstract suspend fun upsertAnchor(anchor: SyncAnchor)

    @Query("DELETE FROM sync_anchors WHERE hostId = :hostId AND scope = :scope")
    abstract suspend fun dropAnchor(
        hostId: String,
        scope: String,
    )

    /** 整份重来：这一条的页全换成 [pages]、续点换成 [anchor]（`null` ＝ 不知道接在哪，下次从头读）。 */
    @Transaction
    open suspend fun replacePages(
        hostId: String,
        sid: String,
        pages: List<RecordPage>,
        anchor: SyncAnchor?,
    ) {
        dropPages(hostId, sid)
        upsertPages(pages)
        trimPages(hostId, sid, RECORD_CACHE_PAGES)
        if (anchor != null) upsertAnchor(anchor) else dropAnchor(hostId, sid)
    }

    /**
     * 加几页（往上翻的那一页 · 末页长了）＋ 续点跟着走（`null` ＝ 续点作废）；[keepAnchor] ⇒ 续点不动。
     * 写完这一条只留最后 [RECORD_CACHE_PAGES] 页。
     */
    @Transaction
    open suspend fun putPages(
        hostId: String,
        sid: String,
        pages: List<RecordPage>,
        anchor: SyncAnchor?,
        keepAnchor: Boolean = false,
    ) {
        upsertPages(pages)
        trimPages(hostId, sid, RECORD_CACHE_PAGES)
        when {
            keepAnchor -> Unit
            anchor != null -> upsertAnchor(anchor)
            else -> dropAnchor(hostId, sid)
        }
    }

    // ---- 删一台 -------------------------------------------------------------

    @Query("DELETE FROM sessions WHERE hostId = :hostId")
    protected abstract suspend fun dropSessions(hostId: String)

    @Query("DELETE FROM record_pages WHERE hostId = :hostId")
    protected abstract suspend fun dropHostPages(hostId: String)

    @Query("DELETE FROM sync_anchors WHERE hostId = :hostId")
    protected abstract suspend fun dropHostAnchors(hostId: String)

    /** 删了一台：它的缓存一并清掉（撤回了，下次连上照那台重取）。 */
    @Transaction
    open suspend fun forgetHost(hostId: String) {
        dropSessions(hostId)
        dropHostPages(hostId)
        dropHostAnchors(hostId)
    }

    companion object {
        /** 记录缓存留最近看过的这么多条会话。 */
        const val RECORD_CACHE_SESSIONS = 50

        /** 一条会话的记录缓存留最后这么多页（离线打开先上这几页，更早的往上翻照那台读）。 */
        const val RECORD_CACHE_PAGES = 3
    }
}
