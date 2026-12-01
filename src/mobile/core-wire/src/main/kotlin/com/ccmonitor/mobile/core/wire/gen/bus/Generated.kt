// 生成的文件（tests/scripts/gen-kotlin-wire.mjs 读 ts-rs 导出的声明出的）。不要手改：改 Rust 那一份类型；生成物只在合并树里重打（`npm run gen:types`），各分支不重打、不提交。
@file:Suppress("ktlint", "detekt:all")
@file:JvmName("GeneratedBusKt")

package com.ccmonitor.mobile.core.wire.gen

import com.squareup.moshi.JsonAdapter

enum class BusAct(val wire: String) {
    ASK("ask"),
    ANSWER("answer"),
    REQUEST("request"),
    INFORM("inform"),
    HANDBACK("handback"),
    CORRECT("correct"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<BusAct> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class BusAgent(
    val id: String,
    val title: String,
    val unread: Long,
    val live: Boolean?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<BusAgent> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("title", { Str }, optional = false, nullable = false),
            Field("unread", { Lng }, optional = false, nullable = false),
            Field("live", { opt(Bool) }, optional = false, nullable = true),
            ),
            { a -> BusAgent(a[0] as String, a[1] as String, a[2] as Long, a[3] as Boolean?) },
            { v -> arrayOf(v.id, v.title, v.unread, v.live) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class BusCommitReq(
    val id: String,
    val token: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<BusCommitReq> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("token", { Str }, optional = false, nullable = false),
            ),
            { a -> BusCommitReq(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.id, v.token) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class BusCommitted(
    val read: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<BusCommitted> = obj(
            listOf(
            Field("read", { U64 }, optional = false, nullable = false),
            ),
            { a -> BusCommitted(a[0] as Long) },
            { v -> arrayOf(v.read) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class BusEnvelopeReq(
    val id: String,
    val from: String,
    val to: String,
    val machine: String? = null,
    val tier: Int? = null,
    val act: BusAct,
    val title: String,
    val re: String? = null,
    val refs: List<String>? = null,
    val text: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<BusEnvelopeReq> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("from", { Str }, optional = false, nullable = false),
            Field("to", { Str }, optional = false, nullable = false),
            Field("machine", { opt(Str) }, optional = true, nullable = true),
            Field("tier", { opt(Int32) }, optional = true, nullable = true),
            Field("act", { BusAct.ADAPTER }, optional = false, nullable = false),
            Field("title", { Str }, optional = false, nullable = false),
            Field("re", { opt(Str) }, optional = true, nullable = true),
            Field("refs", { opt(arr(Str)) }, optional = true, nullable = true),
            Field("text", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> BusEnvelopeReq(a[0] as String, a[1] as String, a[2] as String, a[3] as String?, a[4] as Int?, a[5] as BusAct, a[6] as String, a[7] as String?, a[8] as List<String>?, a[9] as String?) },
            { v -> arrayOf(v.id, v.from, v.to, v.machine, v.tier, v.act, v.title, v.re, v.refs, v.text) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class BusInbox(
    val messages: List<BusInboxItem>,
    val skipped: Long,
    val truncated: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<BusInbox> = obj(
            listOf(
            Field("messages", { arr(BusInboxItem.ADAPTER) }, optional = false, nullable = false),
            Field("skipped", { Lng }, optional = false, nullable = false),
            Field("truncated", { Bool }, optional = false, nullable = false),
            ),
            { a -> BusInbox(a[0] as List<BusInboxItem>, a[1] as Long, a[2] as Boolean) },
            { v -> arrayOf(v.messages, v.skipped, v.truncated) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class BusInboxItem(
    val actSaid: String,
    val line: String,
    val id: String,
    val ts: String,
    val from: String,
    val to: String,
    val tier: Int,
    val act: BusAct,
    val title: String,
    val re: String?,
    val refs: List<String>,
    val text: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<BusInboxItem> = obj(
            listOf(
            Field("act_said", { Str }, optional = false, nullable = false),
            Field("line", { Str }, optional = false, nullable = false),
            Field("id", { Str }, optional = false, nullable = false),
            Field("ts", { Str }, optional = false, nullable = false),
            Field("from", { Str }, optional = false, nullable = false),
            Field("to", { Str }, optional = false, nullable = false),
            Field("tier", { Int32 }, optional = false, nullable = false),
            Field("act", { BusAct.ADAPTER }, optional = false, nullable = false),
            Field("title", { Str }, optional = false, nullable = false),
            Field("re", { opt(Str) }, optional = false, nullable = true),
            Field("refs", { arr(Str) }, optional = false, nullable = false),
            Field("text", { Str }, optional = false, nullable = false),
            ),
            { a -> BusInboxItem(a[0] as String, a[1] as String, a[2] as String, a[3] as String, a[4] as String, a[5] as String, a[6] as Int, a[7] as BusAct, a[8] as String, a[9] as String?, a[10] as List<String>, a[11] as String) },
            { v -> arrayOf(v.actSaid, v.line, v.id, v.ts, v.from, v.to, v.tier, v.act, v.title, v.re, v.refs, v.text) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class BusInboxReq(
    val id: String,
    val lines: Long? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<BusInboxReq> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("lines", { opt(U64) }, optional = true, nullable = true),
            ),
            { a -> BusInboxReq(a[0] as String, a[1] as Long?) },
            { v -> arrayOf(v.id, v.lines) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class BusList(
    val agents: List<BusAgent>,
    val summary: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<BusList> = obj(
            listOf(
            Field("agents", { arr(BusAgent.ADAPTER) }, optional = false, nullable = false),
            Field("summary", { Str }, optional = false, nullable = false),
            ),
            { a -> BusList(a[0] as List<BusAgent>, a[1] as String) },
            { v -> arrayOf(v.agents, v.summary) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class BusPeekReq(
    val id: String,
    val maxLines: Long? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<BusPeekReq> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("max_lines", { opt(U64) }, optional = true, nullable = true),
            ),
            { a -> BusPeekReq(a[0] as String, a[1] as Long?) },
            { v -> arrayOf(v.id, v.maxLines) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class BusPeeked(
    val text: String,
    val token: String?,
    val count: Long,
    val skipped: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<BusPeeked> = obj(
            listOf(
            Field("text", { Str }, optional = false, nullable = false),
            Field("token", { opt(Str) }, optional = false, nullable = true),
            Field("count", { U64 }, optional = false, nullable = false),
            Field("skipped", { U64 }, optional = false, nullable = false),
            ),
            { a -> BusPeeked(a[0] as String, a[1] as String?, a[2] as Long, a[3] as Long) },
            { v -> arrayOf(v.text, v.token, v.count, v.skipped) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class BusSent(
    val id: String,
    val replay: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<BusSent> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("replay", { Bool }, optional = false, nullable = false),
            ),
            { a -> BusSent(a[0] as String, a[1] as Boolean) },
            { v -> arrayOf(v.id, v.replay) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class BusUnread(
    val unread: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<BusUnread> = obj(
            listOf(
            Field("unread", { U64 }, optional = false, nullable = false),
            ),
            { a -> BusUnread(a[0] as Long) },
            { v -> arrayOf(v.unread) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class BusUnreadReq(
    val id: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<BusUnreadReq> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            ),
            { a -> BusUnreadReq(a[0] as String) },
            { v -> arrayOf(v.id) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FamilyHooks(
    val kind: String,
    val name: String,
    val diagnosis: HooksDiagnosis,
    val snippet: String?,
    val source: String,
    val trust: HookTrustDiagnosis?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FamilyHooks> = obj(
            listOf(
            Field("kind", { Str }, optional = false, nullable = false),
            Field("name", { Str }, optional = false, nullable = false),
            Field("diagnosis", { HooksDiagnosis.ADAPTER }, optional = false, nullable = false),
            Field("snippet", { opt(Str) }, optional = false, nullable = true),
            Field("source", { Str }, optional = false, nullable = false),
            Field("trust", { opt(HookTrustDiagnosis.ADAPTER) }, optional = false, nullable = true),
            ),
            { a -> FamilyHooks(a[0] as String, a[1] as String, a[2] as HooksDiagnosis, a[3] as String?, a[4] as String, a[5] as HookTrustDiagnosis?) },
            { v -> arrayOf(v.kind, v.name, v.diagnosis, v.snippet, v.source, v.trust) },
        )
    }
}

sealed interface HookState {
    /** 判别格（`kind`）那个词。 */
    val kind: String

    data object NotInstalled : HookState {
        override val kind: String get() = "not-installed"
    }
    @Suppress("UNCHECKED_CAST")
    data class InstalledViaPath(
        val command: String,
    ) : HookState, Ordered {
        override val kind: String get() = "installed-via-path"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class InstalledAtPath(
        val command: String,
        val path: String,
    ) : HookState, Ordered {
        override val kind: String get() = "installed-at-path"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class PathMissing(
        val command: String,
        val path: String,
    ) : HookState, Ordered {
        override val kind: String get() = "path-missing"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Unknown(
        val command: String,
    ) : HookState, Ordered {
        override val kind: String get() = "unknown"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<HookState> =
            tagged<HookState>(
                "kind",
                listOf(
                Variant("not-installed", HookState.NotInstalled::class.java, obj(
                        listOf(
                        Field("kind", { tag("not-installed") }, optional = false, nullable = false),
                        ),
                        { HookState.NotInstalled },
                        { arrayOf("not-installed") },
                    )),
                Variant("installed-via-path", HookState.InstalledViaPath::class.java, obj(
                        listOf(
                        Field("kind", { tag("installed-via-path") }, optional = false, nullable = false),
                        Field("command", { Str }, optional = false, nullable = false),
                        ),
                        { a -> HookState.InstalledViaPath(a[1] as String) },
                        { v -> arrayOf("installed-via-path", v.command) },
                    )),
                Variant("installed-at-path", HookState.InstalledAtPath::class.java, obj(
                        listOf(
                        Field("kind", { tag("installed-at-path") }, optional = false, nullable = false),
                        Field("command", { Str }, optional = false, nullable = false),
                        Field("path", { Str }, optional = false, nullable = false),
                        ),
                        { a -> HookState.InstalledAtPath(a[1] as String, a[2] as String) },
                        { v -> arrayOf("installed-at-path", v.command, v.path) },
                    )),
                Variant("path-missing", HookState.PathMissing::class.java, obj(
                        listOf(
                        Field("kind", { tag("path-missing") }, optional = false, nullable = false),
                        Field("command", { Str }, optional = false, nullable = false),
                        Field("path", { Str }, optional = false, nullable = false),
                        ),
                        { a -> HookState.PathMissing(a[1] as String, a[2] as String) },
                        { v -> arrayOf("path-missing", v.command, v.path) },
                    )),
                Variant("unknown", HookState.Unknown::class.java, obj(
                        listOf(
                        Field("kind", { tag("unknown") }, optional = false, nullable = false),
                        Field("command", { Str }, optional = false, nullable = false),
                        ),
                        { a -> HookState.Unknown(a[1] as String) },
                        { v -> arrayOf("unknown", v.command) },
                    )),
                ),
            )
    }
}

enum class HookTone(val wire: String) {
    OK("ok"),
    BAD("bad"),
    UNKNOWN("unknown"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<HookTone> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class HookTrustDiagnosis(
    val trusted: Boolean,
    val said: String,
    val tone: HookTone,
    val file: String,
    val line: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HookTrustDiagnosis> = obj(
            listOf(
            Field("trusted", { Bool }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            Field("tone", { HookTone.ADAPTER }, optional = false, nullable = false),
            Field("file", { Str }, optional = false, nullable = false),
            Field("line", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> HookTrustDiagnosis(a[0] as Boolean, a[1] as String, a[2] as HookTone, a[3] as String, a[4] as String?) },
            { v -> arrayOf(v.trusted, v.said, v.tone, v.file, v.line) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HooksDiagnosis(
    val stop: HookState,
    val said: String,
    val tone: HookTone,
    val note: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HooksDiagnosis> = obj(
            listOf(
            Field("stop", { HookState.ADAPTER }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            Field("tone", { HookTone.ADAPTER }, optional = false, nullable = false),
            Field("note", { Str }, optional = false, nullable = false),
            ),
            { a -> HooksDiagnosis(a[0] as HookState, a[1] as String, a[2] as HookTone, a[3] as String) },
            { v -> arrayOf(v.stop, v.said, v.tone, v.note) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HooksReport(
    val supported: Boolean,
    val families: List<FamilyHooks>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HooksReport> = obj(
            listOf(
            Field("supported", { Bool }, optional = false, nullable = false),
            Field("families", { arr(FamilyHooks.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> HooksReport(a[0] as Boolean, a[1] as List<FamilyHooks>) },
            { v -> arrayOf(v.supported, v.families) },
        )
    }
}
